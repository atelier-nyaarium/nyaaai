//! Schema projection cases.

use nyaaai_agentic::schema_projection::{
    clean_schema, nullable_optionals, strict_schema, without_nulls,
};
use nyaaai_contract::json::Value;
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

pub fn project(input: SchemaProjectionProjectInput) -> Outcome<SchemaProjectionProjectResult> {
    let schema = &input.schema;
    let output = match input.projection {
        SchemaProjectionProjectInputProjection::Clean => Value::Object(clean_schema(schema)),
        SchemaProjectionProjectInputProjection::Nullable => {
            Value::Object(nullable_optionals(schema))
        }
        SchemaProjectionProjectInputProjection::WithoutNulls => {
            without_nulls(&Value::Object(schema.clone()), &input.value)
        }
        SchemaProjectionProjectInputProjection::Strict => {
            strict_schema(schema).map_or(Value::Null, Value::Object)
        }
    };
    Ok(SchemaProjectionProjectResult { output })
}
