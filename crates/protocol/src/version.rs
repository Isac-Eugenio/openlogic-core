/// Incrementar a cada mudança incompatível nos tipos de `wire` ou `message`.
///
/// Como o postcard não é auto-descritivo, uma versão divergente significa
/// decodificação silenciosa de lixo; o decoder rejeita envelopes de outras versões.
pub const PROTOCOL_VERSION: u8 = 13;
