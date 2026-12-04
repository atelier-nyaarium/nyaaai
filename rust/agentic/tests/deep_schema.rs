//! A model's nested answer never overflows a worker's stack.

use nyaaai_agentic::schema_projection::without_nulls;
use nyaaai_contract::json::parse_json;

const UNIONS: usize = 31;
const DEPTH: usize = 1000;

#[test]
fn nested_unions_fit_a_worker() {
    let mut defs = Vec::new();
    for at in 0..UNIONS {
        let next = at + 1;
        defs.push(format!(
            r##""u{at}":{{"anyOf":[{{"$ref":"#/$defs/u{next}"}}]}}"##
        ));
    }
    defs.push(format!(
        r##""u{UNIONS}":{{"type":"object","properties":{{"next":{{"$ref":"#/$defs/u0"}}}}}}"##
    ));
    let schema = format!(
        r##"{{"$ref":"#/$defs/u0","$defs":{{{}}}}}"##,
        defs.join(",")
    );
    let text = format!("{}{{}}{}", r#"{"next":"#.repeat(DEPTH), "}".repeat(DEPTH));
    let schema = parse_json(&schema).expect("a schema");
    let value = parse_json(&text).expect("a value");
    let worker = std::thread::Builder::new().stack_size(2 << 20);
    let held = worker
        .spawn(move || without_nulls(&schema, &value) == value)
        .expect("a thread")
        .join();
    assert!(held.expect("no panic"));
}
