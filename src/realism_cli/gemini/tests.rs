use super::*;

fn pixel() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, 1, 1);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header()
        .unwrap()
        .write_image_data(&[44, 77, 99])
        .unwrap();
    bytes
}

#[test]
fn request_is_stateless_and_contains_only_the_image_and_fixed_edit_instructions() {
    let input = pixel();
    let body = request(&input, "9:16").unwrap();
    assert_eq!(body["store"], false);
    assert_eq!(body["model"], "gemini-nano-banana-3");
    assert_eq!(body["input"][0]["data"], STANDARD.encode(input));
    assert_eq!(body["input"][0]["mime_type"], "image/png");
    assert_eq!(body["input"][1]["text"], PROMPT);
    assert_eq!(body["response_format"]["aspect_ratio"], "9:16");
    assert_eq!(body["response_format"]["mime_type"], "image/png");
    assert_eq!(body["response_format"]["background"], "opaque");
    assert!(request(&pixel(), "bad ratio").is_err());
    assert!(request(b"not an image", "16:9").is_err());
}

#[test]
fn uses_final_model_output_and_never_echoes_remote_diagnostics() {
    let expected = pixel();
    let block = json!({"type":"image","mime_type":"image/png","data":STANDARD.encode(&expected)});
    let mut response = json!({"status":"completed","error":null,"steps":[
        {"type":"model_output","content":[{"type":"text","text":"example"},block]},
        {"type":"user_input","content":[{"type":"image","mime_type":"image/png","data":"invalid"}]}
    ]});
    assert_eq!(image(response.to_string().as_bytes()).unwrap(), expected);
    response["steps"][0]["content"][1]["data"] =
        json!(STANDARD.encode(&expected[..expected.len() - 20]));
    assert!(image(response.to_string().as_bytes()).is_err());
    response["steps"][0]["content"][1]["data"] = json!("invalid");
    assert!(image(response.to_string().as_bytes()).is_err());
    response["steps"][0]["type"] = json!("user_input");
    assert!(image(response.to_string().as_bytes()).is_err());
    let error = image(br#"{"error":{"message":"sensitive"}} "#).unwrap_err();
    assert!(!error.contains("sensitive"));
    assert!(image(&vec![b' '; RESPONSE_LIMIT + 1])
        .unwrap_err()
        .contains("16 MiB"));
}
