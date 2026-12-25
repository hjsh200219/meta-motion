use regex::Regex;
use std::collections::BTreeMap;
#[derive(Default, Debug)]
pub(super) struct Element {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<usize>,
    pub content: Vec<Part>,
}
#[derive(Debug)]
pub(super) enum Part {
    Text(String),
    Comment(String),
    Child(usize),
}
pub(super) struct Html {
    pub elements: Vec<Element>,
}
impl Html {
    pub fn parse(src: &str) -> Self {
        let tag = cached_regex!(r#"(?is)<!--.*?-->|<![^>]*>|</?[a-z][^>]*>"#);
        let attr = cached_regex!(r#"([^\s=/'">]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#);
        let mut out = Self {
            elements: vec![Element::default()],
        };
        let mut stack = vec![0usize];
        let mut at = 0;
        for m in tag.find_iter(src) {
            let parent = *stack.last().unwrap();
            if m.start() > at {
                out.elements[parent]
                    .content
                    .push(Part::Text(src[at..m.start()].into()));
            }
            at = m.end();
            let raw = m.as_str();
            if raw.starts_with("<!") {
                if let Some(comment) = raw.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->"))
                {
                    out.elements[parent]
                        .content
                        .push(Part::Comment(comment.into()));
                }
                continue;
            }
            let closing = raw.starts_with("</");
            let inside = raw.trim_start_matches('<').trim_start_matches('/');
            let name = inside
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or("")
                .to_lowercase();
            let current = &out.elements[parent].name;
            if matches!(current.as_str(), "script" | "style") && !(closing && name == *current) {
                out.elements[parent].content.push(Part::Text(raw.into()));
                continue;
            }
            if closing {
                if let Some(i) = stack.iter().rposition(|&i| out.elements[i].name == name) {
                    stack.truncate(i);
                    if stack.is_empty() {
                        stack.push(0)
                    }
                }
                continue;
            }
            let mut attrs = BTreeMap::new();
            for cap in attr.captures_iter(inside[name.len()..].trim_end_matches('>')) {
                let value = (2..=4)
                    .find_map(|i| cap.get(i))
                    .map(|m| m.as_str())
                    .unwrap_or("");
                attrs.insert(
                    cap[1].to_lowercase(),
                    html_escape::decode_html_entities(value).into_owned(),
                );
            }
            let id = out.elements.len();
            out.elements.push(Element {
                name: name.clone(),
                attrs,
                children: vec![],
                content: vec![],
            });
            out.elements[parent].children.push(id);
            out.elements[parent].content.push(Part::Child(id));
            if !raw.ends_with("/>")
                && !matches!(
                    name.as_str(),
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                )
            {
                stack.push(id)
            }
        }
        let parent = *stack.last().unwrap();
        if at < src.len() {
            out.elements[parent]
                .content
                .push(Part::Text(src[at..].into()));
        }
        out
    }
    pub fn text(&self, id: usize) -> String {
        self.elements[id]
            .content
            .iter()
            .map(|p| match p {
                Part::Text(s) => html_escape::decode_html_entities(s).into_owned(),
                Part::Comment(_) => String::new(),
                Part::Child(i) => {
                    if matches!(
                        self.elements[*i].name.as_str(),
                        "script" | "style" | "template"
                    ) {
                        String::new()
                    } else {
                        self.text(*i)
                    }
                }
            })
            .collect()
    }
    pub fn descendant(&self, id: usize, name: &str) -> bool {
        self.elements[id]
            .children
            .iter()
            .any(|&i| self.elements[i].name == name || self.descendant(i, name))
    }
    pub fn count(&self, id: usize, pred: &impl Fn(&Element) -> bool) -> usize {
        self.elements[id]
            .children
            .iter()
            .map(|&i| usize::from(pred(&self.elements[i])) + self.count(i, pred))
            .sum()
    }
    pub fn has_text(&self, id: usize) -> bool {
        self.elements[id].content.iter().any(|p| match p {
            Part::Text(s) | Part::Comment(s) => !s.is_empty(),
            Part::Child(i) => self.has_text(*i),
        })
    }
    pub fn text_nodes(&self, id: usize, out: &mut Vec<String>) {
        let e = &self.elements[id];
        if matches!(e.name.as_str(), "script" | "style" | "template")
            || e.attrs
                .get("data-slot")
                .is_some_and(|s| !s.trim().is_empty())
        {
            return;
        }
        for p in &e.content {
            match p {
                Part::Text(s) => out.push(html_escape::decode_html_entities(s).trim().into()),
                Part::Comment(_) => {}
                Part::Child(i) => self.text_nodes(*i, out),
            }
        }
    }
}
