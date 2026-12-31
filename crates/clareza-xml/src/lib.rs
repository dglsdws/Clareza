//! Minimal XML tree (local names, no namespaces) read with `quick-xml`, and the
//! corresponding writing.

use clareza_i18n::t;
mod write;

pub use write::Writer;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Debug, Clone, Default)]
pub struct Element {
    /// Local name (without namespace prefix).
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// Direct text of the element.
    pub text: String,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// Text of a child, trimmed.
    pub fn child_text(&self, name: &str) -> Option<String> {
        self.child(name).map(|c| c.text.trim().to_owned())
    }
}

/// IDS and BCF stay below 20 levels. A file with thousands of them would
/// overflow the stack, because the tree is walked (and freed) recursively.
const MAX_DEPTH: usize = 100;

pub fn parse(text: &str) -> Result<Element, String> {
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    walk(text, |step| {
        match step {
            Step::Open(_) if stack.len() >= MAX_DEPTH => {
                return Err(t!("xml-too-deep", n = MAX_DEPTH));
            }
            Step::Open(tag) => stack.push(element(&tag.0)?),
            Step::Text(text) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(text);
                }
            }
            Step::Close => {
                let el = stack.pop().ok_or(t!("xml-extra-close"))?;
                close(&mut stack, &mut root, el);
            }
        }
        Ok(())
    })?;
    if !stack.is_empty() {
        return Err(t!("xml-unclosed").into());
    }
    root.ok_or_else(|| t!("xml-empty").into())
}

/// The start of an element.
pub struct Tag<'a>(BytesStart<'a>);

impl Tag<'_> {
    /// Without the namespace.
    pub fn is(&self, name: &str) -> bool {
        self.0.local_name().as_ref() == name
    }

    pub fn attr(&self, name: &str) -> Option<String> {
        let all = self.0.attributes().flatten();
        let mut found = all.filter(|a| a.key.local_name().as_ref() == name);
        let value = found
            .next()?
            .normalized_value(quick_xml::XmlVersion::Implicit1_0);
        Some(value.ok()?.into_owned())
    }
}

pub enum Step<'a> {
    Open(Tag<'a>),
    Text(&'a str),
    Close,
}

/// Goes through the XML without keeping it, for the large ones (a spreadsheet).
pub fn walk(text: &str, mut on: impl FnMut(Step<'_>) -> Result<(), String>) -> Result<(), String> {
    let mut reader = Reader::from_str(text);
    loop {
        let event = reader
            .read_event()
            .map_err(|e| t!("xml-invalid-at", n = reader.error_position(), e = e))?;
        match event {
            Event::Start(e) => on(Step::Open(Tag(e)))?,
            Event::Empty(e) => {
                on(Step::Open(Tag(e)))?;
                on(Step::Close)?;
            }
            Event::End(_) => on(Step::Close)?,
            Event::Text(t) => on(Step::Text(&t.into_inner()))?,
            Event::CData(t) => on(Step::Text(&t.into_inner()))?,
            Event::GeneralRef(r) => {
                if r.is_char_ref() {
                    if let Some(c) = r.resolve_char_ref().map_err(|e| e.to_string())? {
                        on(Step::Text(c.encode_utf8(&mut [0; 4])))?;
                    }
                    continue;
                }
                let known = match r.into_inner().as_ref() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    _ => continue,
                };
                on(Step::Text(known))?;
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

fn element(e: &BytesStart<'_>) -> Result<Element, String> {
    let name = e.local_name().as_ref().to_owned();
    let mut attrs = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(|e| e.to_string())?;
        let key = a.key.local_name().as_ref().to_owned();
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| e.to_string())?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        attrs,
        ..Default::default()
    })
}

fn close(stack: &mut [Element], root: &mut Option<Element>, el: Element) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(el),
        None => *root = Some(el),
    }
}

#[cfg(test)]
mod tests;
