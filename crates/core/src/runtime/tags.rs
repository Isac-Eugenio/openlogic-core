//! Estado das variáveis em execução.
//!
//! `TagStore` é a versão single-threaded (desktop/testes). `SharedTags<N>` é a
//! versão concorrente do firmware: metadados imutáveis + `AtomicU32` por valor
//! + seqlock (`scan_seq`), sem `Mutex` e sem cópia da tabela no scan.

use alloc::collections::BTreeMap;

use core::cell::Cell;
use core::sync::atomic::{AtomicU32, Ordering};

use crate::model::{Binding, DataType, TagId, TagWire, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagError {
    Unknown(TagId),
    TypeMismatch { expected: DataType, got: DataType },
    Full,
}

/// Metadados fixos de uma tag: nunca mudam durante a execução.
#[derive(Debug, Clone, PartialEq)]
pub struct TagMeta {
    pub id: TagId,
    pub name: heapless::String<32>,
    pub data_type: DataType,
    /// Valor com que a tag nasce no `LoadIr`; usado por `ResetBool`.
    pub initial: Value,
    pub binding: Option<Binding>,
}

impl TagMeta {
    pub fn from_wire(tag: &TagWire) -> Self {
        Self {
            id: tag.id,
            name: tag.name.clone(),
            data_type: tag.data_type,
            initial: tag.value,
            binding: tag.binding,
        }
    }

    pub fn to_wire(&self, value: Value) -> TagWire {
        TagWire {
            id: self.id,
            name: self.name.clone(),
            data_type: self.data_type,
            value,
            binding: self.binding,
        }
    }
}

/// Fronteira usada pelo `Vm`: valores de 32 bits, sem trancar a tabela inteira.
pub trait TagBackend {
    fn get(&self, id: TagId) -> Option<Value>;
    fn set(&self, id: TagId, value: Value) -> Result<(), TagError>;
    /// Valor inicial imutável da tag (origem de `ResetBool`).
    fn initial(&self, id: TagId) -> Option<Value>;
    fn for_each_binding(&self, f: &mut dyn FnMut(TagId, Binding));

    /// Chamados no início/fim de cada scan; `SharedTags` usa para o seqlock.
    fn begin_scan(&self) {}
    fn end_scan(&self) {}
}

fn check_type(meta: &TagMeta, value: Value) -> Result<(), TagError> {
    if value.data_type() != meta.data_type {
        return Err(TagError::TypeMismatch {
            expected: meta.data_type,
            got: value.data_type(),
        });
    }
    Ok(())
}

fn encode(value: Value) -> u32 {
    match value {
        Value::Bool(b) => b as u32,
        Value::Int(i) => i as u32,
        Value::Real(f) => f.to_bits(),
        Value::Time(t) => t,
    }
}

fn decode(data_type: DataType, bits: u32) -> Value {
    match data_type {
        DataType::Bool => Value::Bool(bits != 0),
        DataType::Int => Value::Int(bits as i32),
        DataType::Real => Value::Real(f32::from_bits(bits)),
        DataType::Time => Value::Time(bits),
    }
}

/// Tabela single-threaded: `Cell` evita `&mut` sem precisar de lock.
#[derive(Debug, Default)]
pub struct TagStore {
    entries: BTreeMap<TagId, (TagMeta, Cell<Value>)>,
}

impl TagStore {
    pub fn from_wire(tags: &[TagWire]) -> Self {
        let mut entries = BTreeMap::new();
        for tag in tags {
            entries.insert(tag.id, (TagMeta::from_wire(tag), Cell::new(tag.value)));
        }
        Self { entries }
    }

    pub fn get(&self, id: TagId) -> Option<Value> {
        self.entries.get(&id).map(|(_, value)| value.get())
    }

    pub fn set(&self, id: TagId, value: Value) -> Result<(), TagError> {
        let (meta, cell) = self.entries.get(&id).ok_or(TagError::Unknown(id))?;
        check_type(meta, value)?;
        cell.set(value);
        Ok(())
    }

    pub fn entries(&self) -> impl Iterator<Item = TagWire> + '_ {
        self.entries
            .iter()
            .map(|(_, (meta, cell))| meta.to_wire(cell.get()))
    }
}

impl TagBackend for TagStore {
    fn get(&self, id: TagId) -> Option<Value> {
        TagStore::get(self, id)
    }

    fn set(&self, id: TagId, value: Value) -> Result<(), TagError> {
        TagStore::set(self, id, value)
    }

    fn initial(&self, id: TagId) -> Option<Value> {
        self.entries.get(&id).map(|(meta, _)| meta.initial)
    }

    fn for_each_binding(&self, f: &mut dyn FnMut(TagId, Binding)) {
        for (&id, (meta, _)) in &self.entries {
            if let Some(binding) = meta.binding {
                f(id, binding);
            }
        }
    }
}

/// Tabela concorrente para o firmware: um `AtomicU32` por tag + seqlock.
///
/// - `scan_seq` par: valores estáveis; ímpar: scan em andamento.
/// - `get`/`set` são `O(1)` atômicos por valor, sem `Mutex` e sem cópia de tabela.
pub struct SharedTags<const N: usize> {
    meta: [Option<TagMeta>; N],
    values: [AtomicU32; N],
    scan_seq: AtomicU32,
}

impl<const N: usize> Default for SharedTags<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SharedTags<N> {
    pub fn new() -> Self {
        Self {
            meta: core::array::from_fn(|_| None),
            values: core::array::from_fn(|_| AtomicU32::new(0)),
            scan_seq: AtomicU32::new(0),
        }
    }

    pub fn from_wire(tags: &[TagWire]) -> Result<Self, TagError> {
        if tags.len() > N {
            return Err(TagError::Full);
        }
        let mut table = Self::new();
        for (i, tag) in tags.iter().enumerate() {
            table.meta[i] = Some(TagMeta::from_wire(tag));
            table.values[i] = AtomicU32::new(encode(tag.value));
        }
        Ok(table)
    }

    fn index_of(&self, id: TagId) -> Option<usize> {
        self.meta
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|meta| meta.id == id))
    }

    pub fn get(&self, id: TagId) -> Option<Value> {
        let idx = self.index_of(id)?;
        let meta = self.meta[idx].as_ref()?;
        Some(decode(meta.data_type, self.values[idx].load(Ordering::Relaxed)))
    }

    pub fn set(&self, id: TagId, value: Value) -> Result<(), TagError> {
        let idx = self.index_of(id).ok_or(TagError::Unknown(id))?;
        let meta = self.meta[idx].as_ref().ok_or(TagError::Unknown(id))?;
        check_type(meta, value)?;
        self.values[idx].store(encode(value), Ordering::Release);
        Ok(())
    }

    /// Snapshot de um único ciclo, consistente entre todas as tags.
    /// O scan nunca bloqueia; se um ciclo virar durante a leitura, repete.
    pub fn consistent_snapshot(&self) -> heapless::Vec<TagWire, N> {
        loop {
            let s1 = self.scan_seq.load(Ordering::Acquire);
            if s1 & 1 != 0 {
                core::hint::spin_loop();
                continue;
            }
            let mut snap = heapless::Vec::new();
            for (idx, slot) in self.meta.iter().enumerate() {
                if let Some(meta) = slot {
                    let bits = self.values[idx].load(Ordering::Relaxed);
                    let _ = snap.push(meta.to_wire(decode(meta.data_type, bits)));
                }
            }
            let s2 = self.scan_seq.load(Ordering::Acquire);
            if s1 == s2 {
                return snap;
            }
            core::hint::spin_loop();
        }
    }
}

impl<const N: usize> TagBackend for SharedTags<N> {
    fn get(&self, id: TagId) -> Option<Value> {
        SharedTags::get(self, id)
    }

    fn set(&self, id: TagId, value: Value) -> Result<(), TagError> {
        SharedTags::set(self, id, value)
    }

    fn initial(&self, id: TagId) -> Option<Value> {
        self.meta
            .iter()
            .flatten()
            .find(|meta| meta.id == id)
            .map(|meta| meta.initial)
    }

    fn for_each_binding(&self, f: &mut dyn FnMut(TagId, Binding)) {
        for slot in self.meta.iter().flatten() {
            if let Some(binding) = slot.binding {
                f(slot.id, binding);
            }
        }
    }

    fn begin_scan(&self) {
        self.scan_seq.fetch_add(1, Ordering::Relaxed);
    }

    fn end_scan(&self) {
        self.scan_seq.fetch_add(1, Ordering::Release);
    }
}
