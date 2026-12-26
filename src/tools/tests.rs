use super::{FileCall, coding};
use serde_json::{Value, json};

#[test]
fn advertised_arguments_round_trip_to_the_worker() {
    let schema = coding(json!({"name":"bash","description":"Run."}));
    assert_eq!(schema[0]["name"], "bash");
    let described = schema[0]["description"].as_str().unwrap();
    assert!(described.starts_with("Run. ") && described.contains("duration_ms"));
    assert_eq!(schema.as_array().unwrap().len(), 4);
    for (name, mut args) in [
        (
            "read_file",
            json!({"path":"src/a.rs","start_line":1,"end_line":200,
                "more_ranges":[{"start_line":300,"end_line":301}],"outline":false}),
        ),
        (
            "search",
            json!({"query":"foo","glob":"src","ignore_case":true,"after":"src/a.rs:3"}),
        ),
        (
            "apply_patch",
            json!({"path":"a","old_text":"foo","new_text":"",
                "more_edits":[{"path":"b","old_text":"x","new_text":"y"}]}),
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
            // Only arguments added after the first release may be absent.
            let optional = params["properties"][key]["type"]
                .as_array()
                .is_some_and(|t| t.contains(&json!("null")));
            assert_eq!(
                FileCall::parse(name, &missing.to_string()).is_ok(),
                optional
            );
            let mut null = args.clone();
            null[key] = Value::Null;
            assert_eq!(FileCall::parse(name, &null.to_string()).is_ok(), optional);
        }
        let call = FileCall::parse(name, &args.to_string()).unwrap();
        assert_eq!(call.name(), name);
        assert_eq!(call.paths().first().copied(), args["path"].as_str());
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
    let search =
        |query: &str| FileCall::parse("search", &json!({"query":query}).to_string()).is_ok();
    assert!(search(&"é".repeat(256)));
    assert!(!search(&format!("{}x", "é".repeat(256))));
    // An empty query lists files.
    assert!(search(""));
    for query in ["a\nb", "a\rb", "a\0b"] {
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

#[test]
fn grouped_calls_keep_the_single_call_limits() {
    let parse = |name: &str, args: Value| FileCall::parse(name, &args.to_string());
    let read = |more: Value, outline: bool| {
        parse(
            "read_file",
            json!({"path":"a","start_line":1,"end_line":2,"more_ranges":more,"outline":outline}),
        )
        .is_ok()
    };
    let range = |start: u32, end: u32| json!({"start_line":start,"end_line":end});
    assert!(read(json!([]), false));
    assert!(read(json!(vec![range(5, 6); 7]), false));
    assert!(!read(json!(vec![range(5, 6); 8]), false));
    assert!(!read(json!([range(0, 1)]), false));
    assert!(!read(json!([range(1, 201)]), false));
    assert!(read(json!([range(1, 8_388_609)]), true));
    assert!(!read(json!([range(1, 8_388_610)]), true));
    // A range may name another file, under the same path rules.
    let other = |path: Value| json!([{"path":path,"start_line":1,"end_line":2}]);
    assert!(read(other(json!("src/b")), false) && read(other(Value::Null), false));
    for bad in ["../b", "/b", ".env", "", "b/./c"] {
        assert!(!read(other(json!(bad)), false), "{bad}");
    }

    let patch = |more: Value| {
        parse(
            "apply_patch",
            json!({"path":"a","old_text":"x","new_text":"y","more_edits":more}),
        )
    };
    let edit = |path: &str, old: &str| json!({"path":path,"old_text":old,"new_text":""});
    let call = patch(json!([edit("b", "x"), edit("a", "z")])).unwrap();
    assert_eq!(call.paths(), ["a", "b", "a"]);
    assert!(patch(json!(vec![edit("b", "x"); 15])).is_ok());
    assert!(patch(json!(vec![edit("b", "x"); 16])).is_err());
    assert!(patch(json!([edit("b", "")])).is_err());
    let half = "a".repeat(8191);
    assert!(patch(json!([edit("b", &half), edit("c", &half)])).is_ok());
    assert!(patch(json!([edit("b", &half), edit("c", &half), edit("d", "x")])).is_err());
    for bad in ["../b", ".env", "target/b", "/b"] {
        assert!(patch(json!([edit(bad, "x")])).is_err(), "{bad}");
    }
}

#[test]
fn globs_only_narrow_the_eligible_paths() {
    let all = [
        "README.md",
        "app/[id]/page.ts",
        "src/a.rs",
        "src/b/c.rs",
        "srcx.rs",
    ];
    let select = |glob: Value, after: Value| {
        let args = json!({"query":"x","glob":glob,"after":after});
        let Ok(FileCall::Search(search)) = FileCall::parse("search", &args.to_string()) else {
            panic!("invalid search {args}");
        };
        search.select(all.to_vec())
    };
    for (glob, expected) in [
        ("src", &["src/a.rs", "src/b/c.rs"][..]),
        ("./src/", &["src/a.rs", "src/b/c.rs"]),
        ("src/*.rs", &["src/a.rs"]),
        ("src/**/*.rs", &["src/a.rs", "src/b/c.rs"]),
        ("*.rs", &["src/a.rs", "src/b/c.rs", "srcx.rs"]),
        ("app/[id]", &["app/[id]/page.ts"]),
        ("README.md", &["README.md"]),
        (".", &all),
        ("*.env", &[]),
        ("../*", &[]),
    ] {
        assert_eq!(
            select(json!(glob), Value::Null).unwrap(),
            expected,
            "{glob}"
        );
    }
    assert_eq!(select(Value::Null, Value::Null).unwrap(), all);
    assert_eq!(
        select(json!("*.rs"), json!("src/b/c.rs:9")).unwrap(),
        ["src/b/c.rs", "srcx.rs"]
    );
    for (glob, after) in [
        ("!src", "a:1"),
        ("#src", "a:1"),
        ("src", "a"),
        ("src", "a:x"),
    ] {
        assert!(select(json!(glob), json!(after)).is_err(), "{glob} {after}");
    }
}
