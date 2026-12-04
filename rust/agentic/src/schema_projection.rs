//! Provider JSON schema projections.

use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::strict_schema::{MAX_VALIDATE_DEPTH, validate};

/// JSON Schema nodes.
pub type Schema = Object;

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(held) => *held,
        Value::Number(number) => *number != 0.0 && !number.is_nan(),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn without_key(object: &Object, key: &str) -> Object {
    let mut out = Object::new();
    for (held, field) in object.iter() {
        if held != key {
            out.insert(held, field.clone());
        }
    }
    out
}

fn remove_format(node: &Value) -> Value {
    match node {
        Value::Array(items) => Value::Array(items.iter().map(remove_format).collect()),
        Value::Object(object) => {
            let mut out = Object::new();
            for (key, field) in object.iter() {
                let uri = matches!(field.as_str(), Some("uri" | "uri-reference"));
                if key != "format" || !uri {
                    out.insert(key, remove_format(field));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Removes unsupported formats and closes the root object.
pub fn clean_schema(schema: &Schema) -> Schema {
    let mut out = schema.clone();
    if schema.get("$schema").is_some_and(truthy) {
        out = without_key(&out, "$schema");
    }
    if out.get("type").and_then(Value::as_str) == Some("object") {
        out.insert("additionalProperties", Value::Bool(false));
        if let Value::Object(cleaned) = remove_format(&Value::Object(out.clone())) {
            out = cleaned;
        }
    }
    out
}

fn required_of(schema: &Schema) -> Vec<&str> {
    match schema.get("required") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn branches_of(schema: &Schema) -> Vec<&Schema> {
    let branches = match schema.get("anyOf") {
        None | Some(Value::Null) => schema.get("oneOf"),
        held => held,
    };
    match branches {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_object).collect(),
        _ => Vec::new(),
    }
}

fn accepts_null(schema: &Schema) -> bool {
    let type_ = schema.get("type");
    match type_ {
        Some(Value::String(text)) if text == "null" => return true,
        Some(Value::Array(types)) if types.iter().any(|held| held.as_str() == Some("null")) => {
            return true;
        }
        _ => {}
    }
    let branches = branches_of(schema);
    if !branches.is_empty() {
        return branches.into_iter().any(accepts_null);
    }
    if let Some(Value::Array(values)) = schema.get("enum") {
        return values.iter().any(Value::is_null);
    }
    if let Some(held) = schema.get("const") {
        return held.is_null();
    }
    type_.is_none()
}

fn or_null(schema: &Schema) -> Schema {
    if let Some(Value::String(type_)) = schema.get("type")
        && schema.get("enum").is_none()
        && schema.get("const").is_none()
    {
        let mut out = schema.clone();
        out.insert(
            "type",
            Value::Array(vec![Value::from(type_.as_str()), Value::from("null")]),
        );
        return out;
    }
    let mut null = Object::new();
    null.insert("type", Value::from("null"));
    let mut out = Object::new();
    out.insert(
        "anyOf",
        Value::Array(vec![
            Value::Object(without_key(schema, "description")),
            Value::Object(null),
        ]),
    );
    if let Some(description) = schema.get("description") {
        out.insert("description", description.clone());
    }
    out
}

/// Models fill all fields.
pub fn nullable_optionals(schema: &Schema) -> Schema {
    let mut out = schema.clone();
    if let Some(items) = schema.get("items").and_then(Value::as_object) {
        out.insert("items", Value::Object(nullable_optionals(items)));
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(Value::Array(branches)) = schema.get(key) {
            let mapped = branches
                .iter()
                .map(|branch| match branch {
                    Value::Object(object) => Value::Object(nullable_optionals(object)),
                    other => other.clone(),
                })
                .collect();
            out.insert(key, Value::Array(mapped));
        }
    }
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return out;
    };
    let required = required_of(schema);
    let mut fields = Object::new();
    for (key, field) in properties.iter() {
        let Value::Object(field) = field else {
            fields.insert(key, field.clone());
            continue;
        };
        let inner = nullable_optionals(field);
        let held = if required.contains(&key) || accepts_null(&inner) {
            inner
        } else {
            or_null(&inner)
        };
        fields.insert(key, Value::Object(held));
    }
    out.insert("properties", Value::Object(fields));
    out.insert(
        "required",
        Value::Array(properties.keys().map(Value::from).collect()),
    );
    out
}

/// Trials a value's unions and references may spend.
const MAX_TRIALS: usize = 10_000;

/// Unions and references followed at one value.
const MAX_HOPS: usize = 64;

/// Drops nulls a model may send for an absent field. A union keeps a value it holds as sent, else drops them as the first branch by which it then holds. `schema` is normalized.
pub fn without_nulls(schema: &Value, value: &Value) -> Value {
    let Some(node) = schema.as_object() else {
        return value.clone();
    };
    let mut strip = Strip {
        defs: node.get("$defs"),
        trials: MAX_TRIALS,
    };
    strip.node(node, value, 0, 0)
}

struct Strip<'a> {
    defs: Option<&'a Value>,
    trials: usize,
}

impl<'a> Strip<'a> {
    fn definition(&self, reference: &str) -> Option<&'a Schema> {
        let name = reference.strip_prefix("#/$defs/")?;
        self.defs?.as_object()?.get(name)?.as_object()
    }

    fn node(&mut self, node: &'a Schema, value: &Value, hops: usize, depth: usize) -> Value {
        // `validate` refuses what is deeper.
        if depth > MAX_VALIDATE_DEPTH {
            return value.clone();
        }
        if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
            return match self.definition(reference) {
                Some(target) if hops < MAX_HOPS => self.node(target, value, hops + 1, depth + 1),
                _ => value.clone(),
            };
        }
        let properties = node.get("properties").and_then(Value::as_object);
        if properties.is_none() {
            let branches = branches_of(node);
            if !branches.is_empty() {
                return self.union(node, branches, value, hops, depth);
            }
        }
        match value {
            Value::Array(items) => match node.get("items").and_then(Value::as_object) {
                Some(each) => Value::Array(
                    items
                        .iter()
                        .map(|item| self.node(each, item, 0, depth + 1))
                        .collect(),
                ),
                None => value.clone(),
            },
            Value::Object(object) => match properties {
                Some(properties) => self.fields(node, properties, object, depth),
                None => value.clone(),
            },
            other => other.clone(),
        }
    }

    fn union(
        &mut self,
        node: &'a Schema,
        branches: Vec<&'a Schema>,
        value: &Value,
        hops: usize,
        depth: usize,
    ) -> Value {
        if hops >= MAX_HOPS || !self.spend() {
            return value.clone();
        }
        let mut rooted = node.clone();
        if let Some(defs) = self.defs {
            rooted.insert("$defs", defs.clone());
        }
        let rooted = Value::Object(rooted);
        let holds = |held: &Value| validate(&rooted, held).is_empty();
        if holds(value) {
            return value.clone();
        }
        for branch in branches {
            if !self.spend() {
                break;
            }
            let held = self.node(branch, value, hops + 1, depth + 1);
            if holds(&held) {
                return held;
            }
        }
        value.clone()
    }

    /// Whether a trial was left to take.
    fn spend(&mut self) -> bool {
        let left = self.trials > 0;
        self.trials = self.trials.saturating_sub(1);
        left
    }

    fn fields(
        &mut self,
        node: &'a Schema,
        properties: &'a Object,
        object: &Object,
        depth: usize,
    ) -> Value {
        let required = required_of(node);
        let mut out = Object::new();
        for (key, field) in object.iter() {
            let Some(Value::Object(inner)) = properties.get(key) else {
                out.insert(key, field.clone());
                continue;
            };
            if field.is_null() && !required.contains(&key) && !accepts_null(inner) {
                continue;
            }
            out.insert(key, self.node(inner, field, 0, depth + 1));
        }
        Value::Object(out)
    }
}

/// Whether the node takes objects with no fields named and none refused.
fn open_object(schema: &Schema) -> bool {
    let object = match schema.get("type") {
        Some(Value::String(kind)) => kind == "object",
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind.as_str() == Some("object")),
        _ => false,
    };
    let named = matches!(schema.get("properties"), Some(Value::Object(_)));
    let shut = schema.get("additionalProperties") == Some(&Value::Bool(false));
    object && !named && !shut
}

/// Hosts refuse them; the answer is checked against them.
const BOUNDS: [&str; 10] = [
    "minLength",
    "maxLength",
    "pattern",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "minItems",
    "maxItems",
];

/// Closes objects, uses `anyOf`; `None` for what strict mode cannot carry: a reference, a tuple, `allOf`, an open object, an optional field.
fn closed(schema: &Schema) -> Option<Schema> {
    if ["$ref", "$defs", "prefixItems", "allOf"]
        .iter()
        .any(|key| schema.get(key).is_some())
        || matches!(schema.get("additionalProperties"), Some(Value::Object(_)))
        || open_object(schema)
    {
        return None;
    }
    let required = required_of(schema);
    let properties = schema.get("properties").and_then(Value::as_object);
    if properties.is_some_and(|held| held.keys().any(|key| !required.contains(&key))) {
        return None;
    }
    let mut out = BOUNDS
        .iter()
        .fold(schema.clone(), |held, key| without_key(&held, key));
    if let Some(items) = schema.get("items").and_then(Value::as_object) {
        out.insert("items", Value::Object(closed(items)?));
    }
    let branches = branches_of(schema);
    if !branches.is_empty() {
        out = without_key(&out, "oneOf");
        let mapped = branches
            .into_iter()
            .map(|branch| closed(branch).map(Value::Object))
            .collect::<Option<Vec<_>>>()?;
        out.insert("anyOf", Value::Array(mapped));
    }
    if let Some(properties) = properties {
        let mut fields = Object::new();
        for (key, field) in properties.iter() {
            let held = match field {
                Value::Object(node) => Value::Object(closed(node)?),
                other => other.clone(),
            };
            fields.insert(key, held);
        }
        out.insert("properties", Value::Object(fields));
        out.insert("additionalProperties", Value::Bool(false));
    }
    Some(out)
}

/// What a strict `json_schema` sends, or `None` when strict mode cannot carry it: the schema then goes in the prompt.
pub fn strict_schema(schema: &Schema) -> Option<Schema> {
    // Hosts take an object at the root.
    let object = schema.get("type").and_then(Value::as_str) == Some("object");
    if !object || !branches_of(schema).is_empty() {
        return None;
    }
    closed(schema).map(|held| clean_schema(&held))
}
