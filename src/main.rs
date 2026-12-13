use std::{
    collections::HashMap,
    env::var,
    sync::{Arc, Mutex},
};

use logic_core::{
    pipeline::{builds::build::build_all_from_lines, loader::load_file},
    structure::{
        thread::{
            action::{Action, ActionOp},
            condition::{
                Comparison,
                Condition::{self, Cmp},
                ConditionValue,
            },
        },
        var::{
            bool::{BoolCompare, BoolValue},
            var::{VarDecl, VarValue},
        },
    },
};

fn comparisons(condition: &Condition) -> Vec<Comparison> {
    match condition {
        Cmp(comparison) => vec![comparison.clone()],
        Condition::Not(inner) => comparisons(inner),
        Condition::And(left, right) | Condition::Or(left, right) => {
            let mut result = comparisons(left);
            result.extend(comparisons(right));
            result
        }
    }
}

fn get_var_arc(
    var_map: &HashMap<String, Arc<Mutex<VarDecl>>>,
    target_name: &str,
) -> Result<Arc<Mutex<VarDecl>>, String> {
    var_map
        .get(target_name)
        .cloned()
        .ok_or_else(|| format!("a Variavel {} não existe", target_name))
}

fn apply_action(var_act: &mut VarDecl, action: &Action) {
    match action.op {
        ActionOp::Set => match &mut var_act.value {
            VarValue::Bool(_) => {
                var_act.set_value(VarValue::bool(action.value));
            }
            VarValue::Gpio(gpio) => {
                gpio.set_state(action.value);
            }
            _ => {}
        },
        ActionOp::Reset => match &mut var_act.value {
            VarValue::Bool(_) => {
                var_act.set_value(VarValue::bool(BoolValue::False));
            }
            VarValue::Gpio(gpio) => {
                gpio.set_state(BoolValue::False);
            }
            _ => {}
        },
    }
}

fn compare(
    var_map: &HashMap<String, Arc<Mutex<VarDecl>>>,
    condition: &Comparison,
    action: &Action,
) -> Result<BoolValue, String> {
    let cond_bool = {
        let arc_cond = get_var_arc(var_map, &condition.target_name)?;
        let guard_cond = arc_cond
            .lock()
            .map_err(|_| format!("Mutex envenenado em {}", condition.target_name))?;

        if let Some(gpio) = guard_cond.value.as_gpio() {
            gpio.state
        } else if let Some(b) = guard_cond.value.as_bool() {
            b
        } else {
            return Err(format!(
                "Variavel {} não é GPIO nem booleana",
                condition.target_name
            ));
        }
    };

    let current_val = ConditionValue::Bool(cond_bool);
    let matched = match condition.compare {
        BoolCompare::Equal => current_val == condition.value,
        BoolCompare::NotEqual => current_val != condition.value,
    };

    if matched {
        let arc_act = get_var_arc(var_map, &action.target_name)?;
        let mut guard_act = arc_act
            .lock()
            .map_err(|_| format!("Mutex envenenado em {}", action.target_name))?;
 
        apply_action(&mut guard_act, action);

        Ok(BoolValue::True)
    } else {
        Ok(BoolValue::False)
    }
}

fn read_var_value(
    var_map: &HashMap<String, Arc<Mutex<VarDecl>>>,
    name: &str,
) -> Result<VarValue, String> {
    let arc = get_var_arc(var_map, name)?;
    let guard = arc
        .lock()
        .map_err(|_| format!("Mutex envenenado em {name}"))?;
    Ok(guard.value.clone())
}

fn main() {
    let s = load_file("examples/example.logic").unwrap();
    let build = build_all_from_lines(&s).unwrap();

    let mut var_map: HashMap<String, Arc<Mutex<VarDecl>>> = HashMap::new();

    for var in &build.setup.vars {
        let arc_var = Arc::new(Mutex::new(var.clone()));

        var_map.insert(var.clone().name, arc_var);
    }

    let conditons = &build
        .all_rules()
        .iter()
        .flat_map(|x| comparisons(&x.condition))
        .collect::<Vec<Comparison>>();
    let actions = &build
        .all_rules()
        .iter()
        .flat_map(|x| &x.actions)
        .collect::<Vec<&Action>>();

    // 2ª execução: agora `teste` já não é mais FALSE (virou TRUE na 1ª passada), então `matched` é FALSE
    let antes_bomba = read_var_value(&var_map, "bomba").unwrap();
    println!("ANTES  -> bomba: {:?}", antes_bomba);

    let antes_teste = read_var_value(&var_map, "teste").unwrap();
    println!("ANTES  -> teste: {:?}", antes_teste);


    let _compares = conditons
        .iter()
        .zip(actions.iter())
        .map(|(condition, action)| compare(&var_map, condition, action))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    let depois_bomba = read_var_value(&var_map, "bomba").unwrap();
    println!("DEPOIS -> bomba: {:?}", depois_bomba);

    let depois_teste = read_var_value(&var_map, "teste").unwrap();
    println!("DEPOIS -> teste: {:?}", depois_teste);
    
    println!("COMPARES: {:?}", _compares);
}
