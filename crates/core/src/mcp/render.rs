use plif_protocol::{Image, Part};
use serde_json::Value;

const TEXT_LIMIT: usize = 100_000;
const IMAGE_LIMIT: usize = 14 * 1024 * 1024;
const VISIBLE_IMAGES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

pub(super) fn parts(value: &Value, vision: bool) -> Vec<Part> {
    let mut parts = vec![Part::text(text(value))];
    if vision {
        parts.extend(
            blocks(value)
                .iter()
                .filter_map(visible_image)
                .map(Part::Image),
        );
    }
    parts
}

pub(super) fn text(value: &Value) -> String {
    let blocks = blocks(value);
    let mut text = if blocks.is_empty() {
        structured(value).unwrap_or_else(|| value.to_string())
    } else {
        blocks.iter().map(describe).collect::<Vec<_>>().join("\n")
    };
    if text.trim().is_empty() {
        return structured(value).unwrap_or_else(|| "(empty result)".to_owned());
    }
    if text.len() > TEXT_LIMIT {
        text.truncate(text.floor_char_boundary(TEXT_LIMIT));
        text.push_str(
            "\n[Plif cut this result at 100,000 bytes. Ask the server for a smaller part.]",
        );
    }
    text
}

fn blocks(value: &Value) -> &[Value] {
    value["content"]
        .as_array()
        .or_else(|| value["contents"].as_array())
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn structured(value: &Value) -> Option<String> {
    value
        .get("structuredContent")
        .filter(|content| !content.is_null())
        .map(Value::to_string)
}

fn describe(block: &Value) -> String {
    if let Some(text) = block["text"].as_str() {
        return text.to_owned();
    }
    let kind = block["mimeType"]
        .as_str()
        .or_else(|| block["type"].as_str())
        .unwrap_or("data");
    let resource = &block["resource"];
    if let Some(text) = resource["text"].as_str() {
        let uri = resource["uri"].as_str().unwrap_or_default();
        return format!("[resource {uri}]\n{text}");
    }
    if block["data"].is_string() || block["blob"].is_string() || resource["blob"].is_string() {
        return format!("[{kind} content, not shown as text]");
    }
    block.to_string()
}

fn visible_image(block: &Value) -> Option<Image> {
    let media_type = block["mimeType"].as_str()?;
    let data = block["data"].as_str()?;
    (VISIBLE_IMAGES.contains(&media_type) && data.len() <= IMAGE_LIMIT).then(|| Image {
        media_type: media_type.to_owned(),
        data: data.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_blocks_reach_the_model_as_text_and_not_as_escaped_json() {
        let value = json!({"content":[
            {"type":"text","text":"line one\n\"quoted\""},
            {"type":"resource","resource":{"uri":"note://1","text":"inside"}},
            {"type":"resource_link","uri":"note://2","name":"other"}
        ]});
        let text = text(&value);
        assert!(
            text.starts_with("line one\n\"quoted\"\n[resource note://1]\ninside\n"),
            "{text}"
        );
        assert!(text.contains("note://2"), "{text}");
    }

    #[test]
    fn images_are_attached_only_when_the_model_sees_them() {
        let value = json!({"content":[{"type":"image","mimeType":"image/png","data":"aGk="}]});
        assert_eq!(
            parts(&value, false),
            [Part::text("[image/png content, not shown as text]")]
        );
        let seen = parts(&value, true);
        assert_eq!(seen.len(), 2);
        assert!(matches!(&seen[1], Part::Image(image) if image.data == "aGk="));
    }

    #[test]
    fn structured_results_and_empty_results_still_say_something() {
        assert_eq!(
            text(&json!({"content":[],"structuredContent":{"total":3}})),
            "{\"total\":3}"
        );
        assert_eq!(
            text(&json!({"content":[{"type":"text","text":""}]})),
            "(empty result)"
        );
        assert_eq!(
            text(&json!({"resources":[],"templates":[]})),
            "{\"resources\":[],\"templates\":[]}"
        );
        assert_eq!(
            text(&json!({"contents":[{"uri":"note://1","text":"body"}]})),
            "body"
        );
    }

    #[test]
    fn a_long_result_is_cut_and_says_so() {
        let value = json!({"content":[{"type":"text","text":"é".repeat(TEXT_LIMIT)}]});
        let text = text(&value);
        assert!(text.len() < TEXT_LIMIT + 200);
        assert!(text.ends_with("Ask the server for a smaller part.]"));
    }
}
