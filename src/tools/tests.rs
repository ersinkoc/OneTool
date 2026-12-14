use super::{FileCall, coding};
use serde_json::{Value, json};

#[test]
fn advertised_arguments_round_trip_to_the_worker() {
    let bash = json!({"name":"bash"});
    let schema = coding(bash.clone());
    assert_eq!(schema[0], bash);
    assert_eq!(schema.as_array().unwrap().len(), 4);
    for (name, mut args) in [
        (
            "read_file",
            json!({"path":"src/a.rs","start_line":1,"end_line":200}),
        ),
        ("search", json!({"query":"foo"})),
        (
            "apply_patch",
            json!({"path":"a","old_text":"foo","new_text":""}),
        ),
    ] {
        let tool = schema
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap();
        assert_eq!(tool["strict"], true);
        let params = &tool["parameters"];
        assert_eq!(params["additionalProperties"], false);
        let keys = args.as_object().unwrap().keys();
        assert_eq!(params["properties"].as_object().unwrap().len(), keys.len());
        let required = params["required"].as_array().unwrap();
        assert_eq!(required.len(), keys.len());
        for key in keys {
            assert!(required.contains(&json!(key)));
            assert!(params["properties"].get(key).is_some());
            let mut missing = args.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(FileCall::parse(name, &missing.to_string()).is_err());
        }
        let call = FileCall::parse(name, &args.to_string()).unwrap();
        assert_eq!(call.name(), name);
        assert_eq!(call.path(), args["path"].as_str());
        args["extra"] = Value::Null;
        assert!(FileCall::parse(name, &args.to_string()).is_err());
        args.as_object_mut().unwrap().remove("extra");
        args["op"] = json!(name);
        assert_eq!(serde_json::to_value(call).unwrap(), args);
    }
    assert!(FileCall::parse("other", "{}").is_err());
}

#[test]
fn inclusive_read_boundaries() {
    for (start, end, valid) in [
        (0, 1, false),
        (1, 1, true),
        (2, 1, false),
        (1, 201, false),
        (8_388_410, 8_388_609, true),
        (8_388_609, 8_388_610, false),
    ] {
        let args = json!({"path":"a","start_line":start,"end_line":end});
        assert_eq!(
            FileCall::parse("read_file", &args.to_string()).is_ok(),
            valid,
            "{args}"
        );
    }
}

#[test]
fn literal_and_patch_limits_count_utf8_bytes() {
    let search = |query: &str| {
        FileCall::parse("search", &json!({"query":query}).to_string()).is_ok()
    };
    assert!(search(&"é".repeat(256)));
    assert!(!search(&format!("{}x", "é".repeat(256))));
    for query in ["", "a\nb", "a\rb", "a\0b"] {
        assert!(!search(query));
    }
    let patch = |old: &str, new: &str| {
        let args = json!({"path":"a","old_text":old,"new_text":new});
        FileCall::parse("apply_patch", &args.to_string()).is_ok()
    };
    let limit = "é".repeat(4096);
    assert!(patch(&limit, ""));
    assert!(patch("a", &limit));
    assert!(!patch("", "a"));
    assert!(!patch("a", "a"));
    for bad in [format!("{limit}x"), "a\0b".into()] {
        assert!(!patch(&bad, "a"));
        assert!(!patch("a", &bad));
    }
}
