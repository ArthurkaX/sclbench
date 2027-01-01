//! Small XML output tree and card document helpers shared by the LAD modules.

use super::LadXmlError;
use crate::decode_xml_name;
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SW_NS: &str = "http://www.siemens.com/automation/Openness/SW/";

pub(super) struct NodeOut {
    tag: String,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    children: Vec<NodeOut>,
}

impl NodeOut {
    pub(super) fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_owned(),
            attrs: Vec::new(),
            text: None,
            children: Vec::new(),
        }
    }

    pub(super) fn attr(&mut self, name: &str, value: impl Into<String>) {
        self.attrs.push((name.to_owned(), value.into()));
    }

    pub(super) fn set_text(&mut self, value: impl Into<String>) {
        self.text = Some(value.into());
    }

    pub(super) fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some((_, old)) = self.attrs.iter_mut().find(|(key, _)| key == name) {
            *old = value;
        } else {
            self.attrs.push((name.to_owned(), value));
        }
    }

    /// Merge a blank or newline count into the previous sibling of the same
    /// kind, else append one; the prototype adds `NumBLs` to the last `Num`.
    pub(super) fn merge_count(&mut self, key: &str, num: u64) -> Result<(), LadXmlError> {
        if let Some(last) = self.children.last_mut()
            && last.tag == key
        {
            let current = last
                .attrs
                .iter()
                .find(|(name, _)| name == "Num")
                .map(|(_, value)| value.as_str())
                .unwrap_or("0");
            let current: u64 = current.parse().map_err(|_| LadXmlError {
                network: None,
                message: format!("unsupported {key} count {current}"),
            })?;
            last.set_attr("Num", (current + num).to_string());
            return Ok(());
        }
        let mut node = NodeOut::new(key);
        node.attr("Num", num.to_string());
        self.children.push(node);
        Ok(())
    }

    /// Number every descendant in document order starting at `start`.
    pub(super) fn assign_uids(&mut self, start: u64) {
        let mut next = start;
        for child in &mut self.children {
            child.assign_uids_from(&mut next);
        }
    }

    fn assign_uids_from(&mut self, next: &mut u64) {
        self.set_attr("UId", next.to_string());
        *next += 1;
        for child in &mut self.children {
            child.assign_uids_from(next);
        }
    }

    pub(super) fn add<'a>(&'a mut self, tag: &str, attrs: &[(&str, &str)]) -> &'a mut NodeOut {
        let mut node = NodeOut::new(tag);
        for (name, value) in attrs {
            node.attr(name, *value);
        }
        self.children.push(node);
        self.children.last_mut().expect("just added")
    }

    pub(super) fn write(&self, prefix: &str, out: &mut String) {
        out.push_str(prefix);
        out.push('<');
        out.push_str(&self.tag);
        for (name, value) in &self.attrs {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape(value, out, true);
            out.push('"');
        }
        if let Some(text) = &self.text {
            out.push('>');
            escape(text, out, false);
            out.push_str("</");
            out.push_str(&self.tag);
            out.push('>');
        } else if self.children.is_empty() {
            out.push_str(" />");
        } else {
            out.push('>');
            out.push('\n');
            let inner = format!("{prefix}  ");
            for child in &self.children {
                child.write(&inner, out);
                out.push('\n');
            }
            out.push_str(prefix);
            out.push_str("</");
            out.push_str(&self.tag);
            out.push('>');
        }
    }
}

fn escape(value: &str, out: &mut String, attribute: bool) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

pub(super) fn add<'a>(
    parent: &'a mut NodeOut,
    tag: &str,
    attrs: &[(&str, &str)],
) -> &'a mut NodeOut {
    parent.add(tag, attrs)
}

pub(super) fn text<'a>(
    parent: &'a mut NodeOut,
    tag: &str,
    value: impl Into<String>,
    attrs: &[(&str, &str)],
) -> &'a mut NodeOut {
    let node = add(parent, tag, attrs);
    node.set_text(value);
    node
}

pub(super) fn fail<T>(message: impl Into<String>) -> Result<T, LadXmlError> {
    Err(LadXmlError::block(message))
}

pub(super) fn check(ok: bool, message: impl Into<String>) -> Result<(), LadXmlError> {
    if ok { Ok(()) } else { fail(message) }
}

pub(super) fn with_doc<T>(
    bytes: &[u8],
    document: &'static str,
    f: impl FnOnce(Node<'_, '_>) -> Result<T, LadXmlError>,
) -> Result<T, LadXmlError> {
    let text =
        std::str::from_utf8(bytes).map_err(|e| LadXmlError::block(format!("{document}: {e}")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let doc = Document::parse(text).map_err(|e| LadXmlError::block(format!("{document}: {e}")))?;
    f(doc.root_element())
}

pub(super) fn child_elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(|child| child.is_element())
}

pub(super) fn shape(node: Node<'_, '_>, tags: &[&str]) -> Result<(), LadXmlError> {
    let actual: Vec<&str> = child_elements(node).map(|c| c.tag_name().name()).collect();
    check(
        actual == tags,
        format!(
            "unexpected {} children [{}]",
            node.tag_name().name(),
            actual.join(", ")
        ),
    )
}

pub(super) fn fields(node: Node<'_, '_>, names: &str) -> Result<(), LadXmlError> {
    let expected: BTreeSet<&str> = names.split_whitespace().collect();
    let actual: BTreeSet<&str> = node.attributes().map(|a| a.name()).collect();
    check(
        actual == expected,
        format!(
            "unsupported {} attributes [{}]",
            node.tag_name().name(),
            actual.into_iter().collect::<Vec<_>>().join(", ")
        ),
    )
}

pub(super) fn attr<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str, LadXmlError> {
    node.attribute(name).ok_or_else(|| {
        LadXmlError::block(format!("missing {} on {}", name, node.tag_name().name()))
    })
}

pub(super) fn decoded(node: Node<'_, '_>) -> Result<String, LadXmlError> {
    Ok(decode_xml_name(attr(node, "Name")?))
}

pub(super) fn index<'a, 'i>(
    nodes: impl Iterator<Item = Node<'a, 'i>>,
    key: &str,
) -> Result<BTreeMap<String, Node<'a, 'i>>, LadXmlError> {
    let mut result = BTreeMap::new();
    for node in nodes {
        let value = attr(node, key)?.to_owned();
        check(
            !result.contains_key(&value),
            format!("duplicate {key} {value}"),
        )?;
        result.insert(value, node);
    }
    Ok(result)
}
