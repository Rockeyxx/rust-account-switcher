use raswitcher_core::recipe::transforms::{
    Call, Pipeline, apply, apply_one, read_transforms, replace_first, replace_last, split_args,
    substring, without_quotes,
};
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortSplitTransformPipeline", 1) => {
            let pipeline = Pipeline::parse(text(0)?);
            json!([pipeline.text, list(&pipeline.transforms)])
        }
        ("PortCollectTransforms", 1) => list(&read_transforms(text(0)?)),
        ("PortFormatFuncCall", 2) => {
            let args: Option<_> = serde_json::from_value(args[1].clone()).ok()?;
            let call = Call {
                name: text(0)?,
                args: args.unwrap_or_default(),
                rest: "",
            };
            json!(call.to_text())
        }
        ("PortParseLeadingFuncCall", 1) => match Call::read(text(0)?) {
            Some(call) => json!([call.name, list(&call.args), call.rest, true]),
            None => json!(["", null, text(0)?.trim(), false]),
        },
        ("PortSplitFuncArgs", 1) => list(&split_args(text(0)?)),
        ("PortApplyVariableTransformPipeline", 1) => json!(apply(text(0)?)),
        ("PortApplyOneTransform", 2) => json!(apply_one(text(0)?, text(1)?)),
        ("PortUnquoteArg", 1) => json!(without_quotes(text(0)?)),
        ("PortReplaceFirst", 3) => json!(replace_first(text(0)?, text(1)?, text(2)?)),
        ("PortReplaceLast", 3) => json!(replace_last(text(0)?, text(1)?, text(2)?)),
        ("PortSubstringArg", 2) => json!(substring(text(0)?, text(1)?)),
        _ => return None,
    };
    Some(Ok(result))
}

/// Go has no list here if it would be empty.
fn list(texts: &[String]) -> Value {
    if texts.is_empty() {
        Value::Null
    } else {
        json!(texts)
    }
}
