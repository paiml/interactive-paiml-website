//! Minimal zero-dependency HTML/XML DOM builder with deterministic escaping.

const VOID_TAGS: &[&str] = &["meta", "link", "img", "br", "hr", "input"];

/// A single DOM node: element, escaped text, or trusted raw markup (e.g., MathML).
#[derive(Clone)]
pub enum Node {
    Elem(El),
    Text(String),
    Raw(String),
}

/// An HTML/XML element with ordered attributes and child nodes.
#[derive(Clone)]
pub struct El {
    tag: &'static str,
    attrs: Vec<(&'static str, String)>,
    children: Vec<Node>,
}

/// Construct a new element with the given tag name.
pub fn el(tag: &'static str) -> El {
    El {
        tag,
        attrs: Vec::new(),
        children: Vec::new(),
    }
}

/// Escape text content for HTML/XML.
pub fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape an attribute value for double-quoted HTML/XML attributes.
pub fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Percent-encode a string for URL query parameters.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl El {
    /// Add an attribute.
    pub fn attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }

    /// Add a `class` attribute.
    pub fn class(self, value: impl Into<String>) -> Self {
        self.attr("class", value)
    }

    /// Append a child element.
    pub fn child(mut self, child: El) -> Self {
        self.children.push(Node::Elem(child));
        self
    }

    /// Append an optional child element.
    pub fn maybe_child(mut self, child: Option<El>) -> Self {
        if let Some(c) = child {
            self.children.push(Node::Elem(c));
        }
        self
    }

    /// Append multiple child elements.
    pub fn children(mut self, iter: impl IntoIterator<Item = El>) -> Self {
        for c in iter {
            self.children.push(Node::Elem(c));
        }
        self
    }

    /// Append escaped text.
    pub fn text(mut self, value: impl Into<String>) -> Self {
        self.children.push(Node::Text(value.into()));
        self
    }

    /// Append trusted raw markup (Presentation MathML).
    pub fn raw(mut self, value: impl Into<String>) -> Self {
        self.children.push(Node::Raw(value.into()));
        self
    }

    /// Render this element into `out`.
    pub fn render_into(&self, out: &mut String) {
        out.push('<');
        out.push_str(self.tag);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            if !v.is_empty() {
                out.push_str("=\"");
                out.push_str(&escape_attr(v));
                out.push('"');
            }
        }
        out.push('>');
        if VOID_TAGS.contains(&self.tag) {
            return;
        }
        for child in &self.children {
            match child {
                Node::Elem(e) => e.render_into(out),
                Node::Text(t) => out.push_str(&escape_text(t)),
                Node::Raw(r) => out.push_str(r),
            }
        }
        out.push_str("</");
        out.push_str(self.tag);
        out.push('>');
    }
}

/// Render a full HTML5 document with `<!DOCTYPE html>`.
pub fn render_doc(root: &El) -> String {
    let mut out = String::from("<!DOCTYPE html>\n");
    root.render_into(&mut out);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_escaped_html_and_void_tags() {
        let doc = el("html")
            .attr("lang", "en")
            .child(el("head").child(el("meta").attr("charset", "utf-8")))
            .child(
                el("body")
                    .class("dark")
                    .child(el("p").attr("title", "a\"b<c>&d").text("1 < 2 & 3 > 0"))
                    .maybe_child(Some(el("br")))
                    .maybe_child(None)
                    .child(el("div").raw("<math><mi>x</mi></math>"))
                    .child(el("button").attr("disabled", "").text("Go"))
                    .children(vec![el("span").text("ok")]),
            );
        let html = render_doc(&doc);
        assert!(html.starts_with("<!DOCTYPE html>\n"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("title=\"a&quot;b&lt;c&gt;&amp;d\""));
        assert!(html.contains("1 &lt; 2 &amp; 3 &gt; 0"));
        assert!(html.contains("<br>"));
        assert!(html.contains("<math><mi>x</mi></math>"));
        assert!(html.contains("<button disabled>Go</button>"));
    }

    #[test]
    fn encodes_urls_deterministically() {
        assert_eq!(url_encode("a b&c=1_~.-"), "a%20b%26c%3D1_~.-");
    }
}

#[cfg(test)]
mod url_encode_bounds {
    use super::*;

    #[test]
    fn uppercase_ends_pass_through() {
        assert_eq!(url_encode("AZ"), "AZ");
    }

    #[test]
    fn digit_ends_pass_through() {
        assert_eq!(url_encode("09"), "09");
    }

    #[test]
    fn bytes_just_outside_ranges_are_percent_encoded() {
        assert_eq!(url_encode("/:@[`{"), "%2F%3A%40%5B%60%7B");
    }

    #[test]
    fn low_byte_is_zero_padded_uppercase() {
        assert_eq!(url_encode("\n"), "%0A");
    }
}
