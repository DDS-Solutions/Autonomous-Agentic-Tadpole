//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Runner Parser Unit Tests**: Extracted sibling unit tests for `server-rs/src/agent/runner/parser.rs`.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Unit assertion failure in `parser` test suite.
//! - **Telemetry Link**: Search `[parser_tests]` in test logs.

use super::*;

#[test]
fn test_repair_json_unquoted_keys() {
    let input = "{ name: test, args: { file: main.rs } }";
    let repaired = PolyglotParser::repair_json(input);
    // Note: values might still be unquoted if they aren't keys.
    // But keys are fixed: { "name": test, "args": { "file": main.rs } }
    assert!(repaired.contains(r#""name":"#));
    assert!(repaired.contains(r#""args":"#));
    assert!(repaired.contains(r#""file":"#));
}

#[test]
fn test_extract_gemma_format() {
    let input = "I will search now. <|tool_call|>call:list_files{\"path\": \".\"}<tool_call|>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "list_files");
}

#[test]
fn test_extract_xml_format() {
    let input = "Calling tool: <tool_call>{\"name\": \"read_file\", \"arguments\": {\"path\": \"README.md\"}}</tool_call>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "read_file");
    assert_eq!(calls[0].args["path"], "README.md");
}

#[test]
fn test_extract_invoke_tool_format() {
    let input = "Calling tool: <invoke_tool>{\"name\": \"read_file\", \"arguments\": {\"path\": \"README.md\"}}</invoke_tool>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "read_file");
    assert_eq!(calls[0].args["path"], "README.md");
}

#[test]
fn test_extract_execute_tool_format() {
    let input = r#"I will recruit Tadpole now. <execute_tool> <tool_name>execute_tool</tool_name> <tool_input> ```json { "tool_name": "recruit", "tool_input": { "agent_id": "2", "message": "Recruit Tadpole" } } ``` </tool_input> </execute_tool>"#;
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "recruit");
    assert_eq!(calls[0].args["agent_id"], "2");
}

#[test]
fn test_extract_execute_command_format() {
    let input = r#"Action Plan: ```json { "tool_name": "execute_command", "tool_args": { "command": "recruit", "agent_id": "2" } } ```"#;
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "recruit");
    assert_eq!(calls[0].args["agent_id"], "2");
}

#[test]
fn test_extract_xml_with_bare_call() {
    let input = "Here is the tool call: <tool_call>read_file{\"path\": \"foo\"}</tool_call>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "read_file");
    assert_eq!(calls[0].args.get("path").unwrap().as_str().unwrap(), "foo");
}

#[test]
fn test_extract_xml_with_single_word() {
    let input = "Done. <tool_call>complete_mission</tool_call>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "complete_mission");
    assert!(calls[0].args.is_object());
}

#[test]
fn test_scrub_tool_calls() {
    let input = "Thinking... <tool_call>...</tool_call> Done.";
    let scrubbed = PolyglotParser::scrub_tool_calls(input);
    assert_eq!(scrubbed, "Thinking...  Done.");
}

#[test]
fn test_unfenced_json_is_not_extracted_as_tool() {
    let input = "Here is an example package.json configuration:\n{ \"name\": \"my-app\", \"command\": \"build\" }\nLet me know what you think!";
    let res = PolyglotParser::extract(input);
    assert!(res.is_err(), "Conversational unfenced JSON without intent markers should not be parsed as a tool call");
}

#[test]
fn test_extract_function_tag_standard() {
    let input = "<function=search>{\"query\": \"tadpole os\"}</function>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "search");
    assert_eq!(calls[0].args["query"], "tadpole os");
}

#[test]
fn test_extract_function_tag_nested_json() {
    let input = "<function=search>{\"query\": \"hello\", \"filters\": {\"category\": \"news\"}}</function>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "search");
    assert_eq!(calls[0].args["query"], "hello");
    assert_eq!(calls[0].args["filters"]["category"], "news");
}

#[test]
fn test_extract_function_tag_hallucinated_parens() {
    let input = "<function=write_file>({\"path\": \"test.txt\", \"content\": \"hello world\"})";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "write_file");
    assert_eq!(calls[0].args["path"], "test.txt");
    assert_eq!(calls[0].args["content"], "hello world");
}

#[test]
fn test_scrub_function_tags() {
    let input = "Checking repo... <function=search>{\"query\": \"foo\"}</function> Done search.";
    let scrubbed = PolyglotParser::scrub_tool_calls(input);
    assert_eq!(scrubbed, "Checking repo...  Done search.");
}

#[test]
fn test_fallback_scanner_non_ascii_unicode() {
    let input = "Action:\n{\"tool_name\": \"search\", \"query\": \"café 👋 🚀\", \"details\": \"über cool\"}";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "search");
    assert_eq!(calls[0].args["query"], "café 👋 🚀");
}

#[test]
fn test_extract_gemma_symmetric_token() {
    let input = "I will search now. <|tool_call|>call:list_files{\"path\": \".\"}<|tool_call|>";
    let calls = PolyglotParser::extract(input).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "list_files");
}

#[test]
fn test_repair_truncated_json_string() {
    let input = r#"{"name": "test", "args": {"code": "print(1)"#;
    let repaired = PolyglotParser::repair_json(input);
    let val: serde_json::Value = serde_json::from_str(&repaired).expect("Should parse healed JSON");
    assert_eq!(val["name"], "test");
    assert_eq!(val["args"]["code"], "print(1)");
}

#[test]
fn test_repair_truncated_json_array() {
    let input = r#"{"items": [1, 2,"#;
    let repaired = PolyglotParser::repair_json(input);
    let val: serde_json::Value = serde_json::from_str(&repaired).expect("Should parse healed JSON");
    assert_eq!(val["items"], serde_json::json!([1, 2]));
}

#[test]
fn test_repair_truncated_json_trailing_colon() {
    let input = r#"{"name": "run", "args":"#;
    let repaired = PolyglotParser::repair_json(input);
    let val: serde_json::Value = serde_json::from_str(&repaired).expect("Should parse healed JSON");
    assert_eq!(val["name"], "run");
    assert!(val["args"].is_null());
}

#[test]
fn test_valid_json_with_code_string_not_corrupted() {
    let input = r#"<tool_call>{"name": "write_file", "arguments": {"path": "a.rs", "content": "struct S { name: String } // note, ref: cell"}}</tool_call>"#;
    let calls = PolyglotParser::extract(input).expect("Valid JSON with Rust struct code must not be corrupted by repair_json");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "write_file");
    let content = calls[0].args["content"].as_str().unwrap();
    assert!(content.contains("struct S { name: String }"));
}

#[test]
fn test_scan_balanced_object_nested_and_strings() {
    let input = r#"<function=filter>{"pattern": "}", "depth": 2, "options": {"enabled": true}}</function>"#;
    let calls = PolyglotParser::extract(input).expect("String literal containing closing brace must not truncate arguments");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "filter");
    assert_eq!(calls[0].args["pattern"], "}");
    assert_eq!(calls[0].args["depth"], 2);
    assert_eq!(calls[0].args["options"]["enabled"], true);
}

#[test]
fn test_gemma_nested_json() {
    let input = r#"I will call tool. <|tool_call|>call:configure{"network": {"proxy": "http://127.0.0.1:8080", "retry": 3}, "active": true}<|tool_call|>"#;
    let calls = PolyglotParser::extract(input).expect("Gemma call with nested JSON must not be truncated at the first brace");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "configure");
    assert_eq!(calls[0].args["network"]["retry"], 3);
    assert_eq!(calls[0].args["active"], true);
}

#[test]
fn test_wrapper_stale_args_stripped_and_validated() {
    let input = r#"Action Plan: ```json { "tool_name": "execute_command", "tool_args": { "command": "recruit", "agent_id": "2", "depth": 1 } } ```"#;
    let calls = PolyglotParser::extract(input).expect("Execute command wrapper should be resolved");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "recruit");
    assert!(calls[0].args.get("command").is_none(), "command wrapper field must be pruned from tool args");
    assert!(calls[0].args.get("tool_name").is_none(), "tool_name wrapper field must be pruned from tool args");
    assert_eq!(calls[0].args["agent_id"], "2");
    assert_eq!(calls[0].args["depth"], 1);
}

#[test]
fn test_wrapper_invalid_tool_name_rejected() {
    let input = r#"Action Plan: ```json { "tool_name": "execute_command", "tool_args": { "command": "rm -rf /", "target": "root" } } ```"#;
    let res = PolyglotParser::extract(input);
    assert!(res.is_err(), "Non-identifier tool names with spaces or operators must be rejected");
}

#[test]
fn test_cross_format_dedup() {
    let input = r#"
    <tool_call>{"name": "reboot", "arguments": {"force": true}}</tool_call>
    <execute_tool>
      <tool_name>reboot</tool_name>
      <tool_input>{"force": true}</tool_input>
    </execute_tool>
    "#;
    let calls = PolyglotParser::extract(input).expect("Should extract tool call");
    assert_eq!(calls.len(), 1, "Duplicate tool call across XML and wrapper formats must be collapsed into one");
}

#[test]
fn test_truncated_xml_tag_at_eof_salvaged() {
    let input = r#"I will execute search now. <tool_call>{"name": "find_file", "arguments": {"pattern": "main.rs"#;
    let calls = PolyglotParser::extract(input).expect("Truncated tool call at EOF without closing tag must be salvaged");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "find_file");
    assert_eq!(calls[0].args["pattern"], "main.rs");
}

#[test]
fn test_flat_arguments_fallback() {
    let input = r#"<tool_call>{"name": "get_weather", "location": "Paris", "units": "celsius"}</tool_call>"#;
    let calls = PolyglotParser::extract(input).expect("Flat arguments must be preserved in args dictionary");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "get_weather");
    assert_eq!(calls[0].args["location"], "Paris");
    assert_eq!(calls[0].args["units"], "celsius");
}

#[test]
fn test_malformed_function_tag_with_prefix_does_not_panic() {
    // Regression test for parser.rs double-offset OOB panic when `<function=` appears after prefix text
    // without a balanced JSON object.
    let cases = [
        "hello world <function=bad_call",
        "Thinking... <function=read_file> not json at all",
        "prefix <function=x>{ \"a\": 1",
        "🔥🚀 <function=foo 🦀🌍 <function=bar",
        "prefix <function=bad1 <function=read_file>{\"path\":\"README.md\"}</function>",
    ];
    for case in &cases {
        let res = PolyglotParser::extract(case);
        if case.contains("README.md") {
            let calls = res.expect("Valid trailing function call after malformed tag must still extract");
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].name, "read_file");
            assert_eq!(calls[0].args["path"], "README.md");
        } else {
            assert!(res.is_err(), "Malformed input without valid JSON must return Err, not panic: {}", case);
        }
    }
}

#[test]
fn test_multibyte_utf8_boundaries_and_max_input_truncation_do_not_panic() {
    // 3-byte Unicode whitespace U+3000 before bare call without JSON must advance on char boundary.
    assert!(PolyglotParser::extract("\u{3000}call:foo not json \u{3000}call:bar").is_err());
    // Valid bare call preceded by U+3000 must still extract cleanly.
    let calls = PolyglotParser::extract("\u{3000}call:ping{\"ok\":true}").expect("Unicode prefix bare call");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "ping");

    // Input exceeding MAX_INPUT_LEN where byte 1_048_576 lands inside a 4-byte emoji must not panic.
    let oversized = format!("a{}", "🦀".repeat(MAX_INPUT_LEN / 4 + 10));
    assert!(PolyglotParser::extract(&oversized).is_err());
}

// Metadata: [parser_tests]
