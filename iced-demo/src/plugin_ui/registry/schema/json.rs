//! JSON Schema describes the parsed TOML subset and the inert preview envelope.
//! The loader additionally enforces byte/aggregate budgets and cross-file rules.
use super::{SUPPORTED, Value, limits};
use serde_json::json;

const SCHEMA: &str = "https://json-schema.org/draft/2020-12/schema"; // i18n-ignore: JSON Schema dialect
const STRING: &str = "string"; // i18n-ignore: JSON string
const OBJECT: &str = "object"; // i18n-ignore: JSON object
const ARRAY: &str = "array"; // i18n-ignore: JSON array
const BOOLEAN: &str = "boolean"; // i18n-ignore: JSON bool
const NUMBER: &str = "number"; // i18n-ignore: JSON number

fn segment() -> Value {
    json!({
        "type": STRING, "pattern": "^[a-zA-Z0-9_-]{1,255}$", // i18n-ignore: segment pattern
        "not": {"pattern": "^([Cc][Oo][Nn]|[Aa][Uu][Xx]|[Pp][Rr][Nn]|[Nn][Uu][Ll]|[Cc][Oo][Mm][0-9]|[Ll][Pp][Tt][0-9])$"} // i18n-ignore: reserved device names
    })
}

pub fn manifest_schema() -> Value {
    let path = json!({
        "type": STRING, "pattern": "^ui/[a-zA-Z0-9_-]{1,255}\\.xml$" // i18n-ignore: entry point syntax
    });
    let label = json!({
        "type":STRING,"pattern":"\\S","maxLength":limits::DATA_STRING, // i18n-ignore: nonempty manifest label
        "not":{"pattern":"[\\u0000-\\u001f\\u007f-\\u009f]"} // i18n-ignore: control characters
    });
    let public = |kind: &str, default: Value| {
        json!({
            "properties":{"type":{"const":kind},"default":default,"options":false} // i18n-ignore: public field keys
        })
    };
    let field = json!({
        "type":OBJECT,"required":["key","type"], // i18n-ignore: manifest field members
        "properties":{"key":segment()}, // i18n-ignore: field key
        "oneOf":[ // i18n-ignore: field type union
            public("bool",json!({"type":BOOLEAN})), // i18n-ignore: boolean field
            public("int",json!({"type":"integer","minimum":i64::MIN,"maximum":i64::MAX})), // i18n-ignore: integer field
            public("float",json!({"type":NUMBER})), // i18n-ignore: float field
            public("text",json!({"type":STRING,"maxLength":limits::DATA_STRING})), // i18n-ignore: text field
            {
                "required":["options"], // i18n-ignore: enum options
                "properties":{ // i18n-ignore: enum field members
                    "type":{"const":"enum"}, "default":{"type":STRING}, // i18n-ignore: enum default
                    "options":{"type":ARRAY,"minItems":1,"uniqueItems":true,"items":label} // i18n-ignore: distinct options
                }
            },
            {"properties":{"type":{"const":"secret"},"default":false,"options":false}} // i18n-ignore: secret field constraints
        ]
    });
    let ui = json!({
        "type":OBJECT,"required":["format"],"additionalProperties":false, // i18n-ignore: UI section
        "properties":{ // i18n-ignore: UI members
            "format":{"const":format!("{}.{}",SUPPORTED.0,SUPPORTED.1)}, // i18n-ignore: manifest format
            "popup":path,"settings":path, // i18n-ignore: UI entry points
            "windows":{"type":OBJECT,"propertyNames":segment(),"additionalProperties":path}, // i18n-ignore: named windows
            "refresh":{"type":STRING,"pattern":"^0*(([3-9][0-9]|[1-9][0-9]{2,})s|[1-9][0-9]*[mhd])$"}, // i18n-ignore: refresh duration
            "variants":{"type":OBJECT,"additionalProperties":{ // i18n-ignore: reserved variants
                "type":OBJECT,"additionalProperties":{"type":STRING} // i18n-ignore: variant parent
            }}
        }
    });
    json!({
        "$schema":SCHEMA,"type":OBJECT, // i18n-ignore: manifest root
        "required":["id","publisher","version","ui"], // i18n-ignore: required shell subset
        "properties":{ // i18n-ignore: manifest members
            "id":segment(),"publisher":label,"version":label,"ui":ui, // i18n-ignore: package fields
            "fields":{"type":ARRAY,"items":field} // i18n-ignore: field list
        }
    })
}

pub fn fixture_schema() -> Value {
    let action = json!({
        "type":OBJECT,"required":["id","args"],"additionalProperties":false, // i18n-ignore: inert action
        "properties":{ // i18n-ignore: signature fields
            "id":{"type":STRING,"pattern":"^[a-z0-9-]{1,64}$"}, // i18n-ignore: action id syntax
            "args":{"type":ARRAY,"maxItems":limits::DATA_ARRAY,"items":{ // i18n-ignore: argument list
                "enum":[STRING,BOOLEAN,"bool","int","integer",NUMBER,"null",ARRAY,OBJECT] // i18n-ignore: fixture argument types
            }}
        }
    });
    let scalar = json!({
        "type":[STRING,NUMBER,BOOLEAN],"maxLength":limits::DATA_STRING // i18n-ignore: public scalar values
    });
    let data = json!({"$ref":"#/$defs/data"}); // i18n-ignore: recursive fixture data
    let object = json!({
        "type":OBJECT, "maxProperties":limits::DATA_KEYS, // i18n-ignore: object bound
        "propertyNames":{"maxLength":limits::DATA_STRING}, "additionalProperties":data // i18n-ignore: object entries
    });
    let data_type = json!({
        "anyOf":[ // i18n-ignore: JSON value union
            scalar, object, {"type":"null"}, // i18n-ignore: explicit null is present data
            {"type":ARRAY,"maxItems":limits::DATA_ARRAY,"items":data} // i18n-ignore: array entries
        ]
    });
    json!({
        "$schema":SCHEMA, "$defs":{"data":data_type}, // i18n-ignore: fixture definitions
        "type":OBJECT,"required":["clock"],"additionalProperties":false, // i18n-ignore: fixture envelope
        "properties":{ // i18n-ignore: fixture members
            "clock":{"type":STRING,"format":"date-time", // i18n-ignore: fixture clock
                "pattern":"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-5][0-9](\\.[0-9]{1,9})?(Z|\\+00:00)$"}, // i18n-ignore: UTC instant
            "locale":{"type":[STRING,"null"],"minLength":1,"maxLength":35}, // i18n-ignore: nullable locale
            "data":data,"tokens":object, // i18n-ignore: fixture roots
            "stale":{"type":BOOLEAN},"error":{"type":BOOLEAN}, // i18n-ignore: preview states
            "settings":{"type":OBJECT,"propertyNames":segment(),"additionalProperties":scalar}, // i18n-ignore: public settings
            "secret_presence":{"type":OBJECT,"propertyNames":segment(),"additionalProperties":{"type":BOOLEAN}}, // i18n-ignore: secret flags only
            "actions":{"type":ARRAY,"maxItems":limits::DATA_ARRAY,"items":action} // i18n-ignore: mock actions
        },
        "if":{"required":["data"]}, // i18n-ignore: snapshot state selector
        "then":{"properties":{"error":{"const":false}}}, // i18n-ignore: ready/stale
        "else":{"properties":{"stale":{"const":false}}} // i18n-ignore: loading/error
    })
}
