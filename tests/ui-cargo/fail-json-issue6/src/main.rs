fn main() {
    let schema = serde_json::json!({"type": "string"});
    let validator = jsonschema::validator_for(&schema).unwrap();
    println!("{}", validator.is_valid(&serde_json::json!("example")));
}
