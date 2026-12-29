//! Tokens to an [`ast::File`]. Recursive descent; an error skips to the next
//! line and carries on, so one typo does not hide the rest of the file.

use crate::ast::*;
use crate::lexer::{Problem, Tok, Token, lex, unescaped};
use crate::text::Text;

pub fn parse(file: usize, text: &str) -> (File, Vec<Problem>) {
    let (tokens, lex_errors) = lex(file, text);
    let mut p = Parser { tokens, at: 0, errors: lex_errors, out: File::default(), deploying: false };
    p.file();
    p.errors.sort_by_key(|e| (e.span.line, e.span.col));
    (p.out, p.errors)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    errors: Vec<Problem>,
    out: File,
    /// Inside a `deployment { }` block, where `instanceOf` means something.
    deploying: bool,
}

/// An error already recorded; the caller only has to recover.
struct Failed;
type Res<T> = Result<T, Failed>;

/// Said wherever a view asks for lines with corners.
const ORTHO: &str = "'ortho' routing is not supported yet; lines are drawn as curves.";

impl Parser {
    fn peek(&self) -> &Tok {
        &self.tokens[self.at].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        &self.tokens[(self.at + n).min(self.tokens.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.at].span
    }

    /// The line of the last token taken.
    fn last_line(&self) -> u32 {
        self.tokens[self.at.saturating_sub(1)].span.line
    }

    fn next(&mut self) -> Tok {
        let tok = self.tokens[self.at].tok.clone();
        if self.at < self.tokens.len() - 1 {
            self.at += 1;
        }
        tok
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == tok {
            self.next();
            true
        } else {
            false
        }
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == word)
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.is_word(word) {
            self.next();
            true
        } else {
            false
        }
    }

    fn fail<T>(&mut self, span: Span, message: impl Into<String>) -> Res<T> {
        self.errors.push(Problem::error(span, message));
        Err(Failed)
    }

    fn unexpected<T>(&mut self, wanted: &str) -> Res<T> {
        let found = self.peek().describe();
        self.fail(self.span(), format!("Expected {wanted}, found {found}."))
    }

    fn expect(&mut self, tok: Tok) -> Res<()> {
        if self.eat(&tok) { Ok(()) } else { self.unexpected(&tok.describe()) }
    }

    fn ident(&mut self, what: &str) -> Res<String> {
        match self.peek() {
            Tok::Ident(_) => match self.next() {
                Tok::Ident(s) => Ok(s),
                _ => unreachable!(),
            },
            _ => self.unexpected(what),
        }
    }

    fn string(&mut self, what: &str) -> Res<String> {
        match self.peek() {
            Tok::Str(_) => match self.next() {
                Tok::Str(s) => Ok(s),
                _ => unreachable!(),
            },
            _ => self.unexpected(what),
        }
    }

    /// A string that may be Markdown: one in three quotes is.
    fn text(&mut self, what: &str) -> Res<Text> {
        let markdown = self.tokens[self.at].markdown;
        let said = self.string(what)?;
        Ok(if markdown { Text::markdown(said) } else { Text::plain(said) })
    }

    fn opt_text(&mut self) -> Option<Text> {
        matches!(self.peek(), Tok::Str(_)).then(|| self.text("a string").ok()).flatten()
    }

    fn opt_string(&mut self) -> Option<String> {
        match self.peek() {
            Tok::Str(_) => match self.next() {
                Tok::Str(s) => Some(s),
                _ => unreachable!(),
            },
            _ => None,
        }
    }

    /// After an error: on to the first token of a later line, stepping over
    /// any `{ ... }` on the way, and stopping short of a `}` that closes the
    /// block the error was in.
    fn recover(&mut self, from_line: u32) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::LBrace => depth += 1,
                Tok::RBrace if depth == 0 => return,
                Tok::RBrace => depth -= 1,
                _ if depth == 0 && self.span().line > from_line => return,
                _ => {}
            }
            self.next();
        }
    }

    /// `{ item* }`, each item recovering on its own.
    fn block(&mut self, mut item: impl FnMut(&mut Self) -> Res<()>) -> Res<()> {
        self.expect(Tok::LBrace)?;
        loop {
            while self.eat(&Tok::Semi) || self.eat(&Tok::Comma) {}
            if self.eat(&Tok::RBrace) {
                return Ok(());
            }
            if *self.peek() == Tok::Eof {
                return self.unexpected("'}'");
            }
            let (line, before) = (self.span().line, self.at);
            if item(self).is_err() {
                self.recover(line);
                // Always move, or an item that fails without consuming
                // anything would be tried forever.
                if self.at == before && *self.peek() != Tok::RBrace {
                    self.next();
                }
            }
        }
    }

    fn skip_block(&mut self) -> Res<()> {
        self.expect(Tok::LBrace)?;
        let mut depth = 1;
        while depth > 0 {
            match self.next() {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth -= 1,
                Tok::Eof => return self.unexpected("'}'"),
                _ => {}
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ file --

    fn file(&mut self) {
        loop {
            let span = self.span();
            let result = match self.peek().clone() {
                Tok::Eof => return,
                Tok::Ident(word) => match word.as_str() {
                    "specification" => {
                        self.next();
                        self.block(Self::spec_item)
                    }
                    "model" => {
                        self.next();
                        let mut items = Vec::new();
                        let r = self.block(|p| p.model_item(&mut items));
                        self.out.model.append(&mut items);
                        r
                    }
                    "deployment" => {
                        self.next();
                        let mut items = Vec::new();
                        self.deploying = true;
                        let r = self.block(|p| p.model_item(&mut items));
                        self.deploying = false;
                        self.out.deployment.append(&mut items);
                        r
                    }
                    "views" => {
                        self.next();
                        let folder = self.opt_string().unwrap_or_default();
                        self.out.views_blocks.push(ViewsBlock { folder, styles: Vec::new() });
                        self.block(Self::views_item)
                    }
                    "global" => {
                        self.next();
                        self.block(Self::global_item)
                    }
                    "import" => self.import(),
                    // `diff`: a change to the model that is only planned.
                    "likec4lib" | "diff" => {
                        self.next();
                        self.warn(
                            span,
                            format!("'{word}' blocks are not supported yet; this one is ignored."),
                        );
                        while !matches!(self.peek(), Tok::LBrace | Tok::Eof) {
                            self.next();
                        }
                        self.skip_block()
                    }
                    _ => self.unexpected("'specification', 'model', 'deployment' or 'views'"),
                },
                _ => self.unexpected("'specification', 'model', 'deployment' or 'views'"),
            };
            if result.is_err() {
                let before = self.at;
                self.recover(span.line);
                if self.at == before {
                    self.next();
                }
            }
        }
    }

    fn import(&mut self) -> Res<()> {
        self.next();
        let mut names = Vec::new();
        let braced = self.peek() == &Tok::LBrace;
        if braced {
            self.block(|p| {
                names.push(p.reference()?);
                Ok(())
            })?;
        } else {
            names.push(self.reference()?);
            while self.eat(&Tok::Comma) {
                names.push(self.reference()?);
            }
            self.eat(&Tok::Semi);
        }
        let project = if self.eat_word("from") {
            let span = self.span();
            Some((self.string("a project name in quotes")?, span))
        } else if braced {
            None
        } else {
            return self.unexpected("'from'");
        };
        self.out.imports.push(Import { names, project });
        self.eat(&Tok::Semi);
        Ok(())
    }

    // --------------------------------------------------- specification --

    fn spec_item(&mut self) -> Res<()> {
        let span = self.span();
        let word = self.ident("'element', 'deploymentNode', 'relationship', 'tag' or 'color'")?;
        match word.as_str() {
            "element" | "relationship" | "deploymentNode" => {
                // Its span is where its name is written.
                let span = self.span();
                let mut kind =
                    KindDef { name: self.ident("a name for this kind")?, span, ..Default::default() };
                if *self.peek() == Tok::LBrace {
                    self.block(|p| {
                        if matches!(p.peek(), Tok::Hash(_)) {
                            p.tags(&mut kind.tags);
                            return Ok(());
                        }
                        if p.is_word("style") && *p.peek_at(1) == Tok::LBrace {
                            p.next();
                            return p.style_block(&mut kind.style);
                        }
                        if p.is_word("link") {
                            kind.links.push(p.link()?);
                            return Ok(());
                        }
                        if p.is_word("metadata") && *p.peek_at(1) == Tok::LBrace {
                            p.next();
                            return p.metadata_block(&mut kind.metadata);
                        }
                        if p.is_word("descriptionFile") {
                            kind.description_file = Some(p.description_file()?);
                            return Ok(());
                        }
                        if p.at_words() {
                            return p.words_prop(&mut kind.words);
                        }
                        // A relationship kind takes its style without the
                        // `style { }` around it.
                        p.style_prop(&mut kind.style)
                    })?;
                }
                self.out.specs.push(match word.as_str() {
                    "element" => SpecItem::Element(kind),
                    "deploymentNode" => SpecItem::Node(kind),
                    _ => SpecItem::Relationship(kind),
                });
                Ok(())
            }
            "tag" => {
                let name = self.ident("a tag name")?;
                let mut color = None;
                if *self.peek() == Tok::LBrace {
                    self.block(|p| {
                        let at = p.span();
                        match p.ident("'color'")?.as_str() {
                            "color" => {
                                p.eat(&Tok::Colon);
                                let at = p.span();
                                color = Some((p.color_value()?, at));
                                Ok(())
                            }
                            word => p.fail(
                                at,
                                format!("A tag is given only a color, as in tag {name} {{ color red }}: found '{word}'."),
                            ),
                        }
                    })?;
                }
                self.out.specs.push(SpecItem::Tag { name, color });
                Ok(())
            }
            "color" => {
                let name = self.ident("a color name")?;
                let value = self.color_value()?;
                self.out.specs.push(SpecItem::Color { name, value, span });
                Ok(())
            }
            _ => self.fail(
                span,
                format!(
                    "Expected 'element', 'deploymentNode', 'relationship', 'tag' or 'color', found '{word}'."
                ),
            ),
        }
    }

    /// A color: a name, `#rrggbb`, or `rgb(255, 0, 0)` and `rgba(44 8 128
    /// / 50%)`, kept as written without the spaces.
    fn color_value(&mut self) -> Res<String> {
        let value = self.value()?;
        if !(matches!(value.as_str(), "rgb" | "rgba") && self.eat(&Tok::LParen)) {
            return Ok(value);
        }
        let mut parts = Vec::new();
        while !self.eat(&Tok::RParen) {
            match self.next() {
                Tok::Num(n) => parts.push(n),
                Tok::Comma => {}
                _ => {
                    self.at -= 1;
                    return self.unexpected("a number, or ')'");
                }
            }
        }
        Ok(format!("{value}({})", parts.join(",")))
    }

    /// Whether what is next is one of the properties of [`Words`].
    fn at_words(&self) -> bool {
        matches!(self.peek(), Tok::Ident(key) if Words::NAMES.contains(&key.as_str()))
    }

    /// `title 'Shop'` or `title: 'Shop'`, at one of the properties of
    /// [`Words`].
    fn words_prop(&mut self, words: &mut Words) -> Res<()> {
        let key = self.ident("a property")?;
        self.eat(&Tok::Colon);
        words.set(&key, self.text("a string")?);
        Ok(())
    }

    /// Read the title and technology. The middle string is a summary on
    /// elements and deployment nodes, a description on instances and lines.
    fn words_in_order(&mut self, words: &mut Words) -> Option<Text> {
        words.title = self.opt_string();
        words.title.as_ref()?;
        self.eat(&Tok::Comma);
        let text = self.opt_text()?;
        self.eat(&Tok::Comma);
        words.technology = self.opt_string();
        Some(text)
    }

    /// From the word `descriptionFile`: the path, and where it is written.
    fn description_file(&mut self) -> Res<(String, Span)> {
        self.next();
        self.eat(&Tok::Colon);
        let at = self.span();
        Ok((self.value()?, at))
    }

    /// From the word `link`: where it goes, and what it is called.
    fn link(&mut self) -> Res<(String, Option<String>)> {
        self.next();
        self.eat(&Tok::Colon);
        let url = self.value()?;
        Ok((url, self.opt_string()))
    }

    fn style_block(&mut self, style: &mut StyleProps) -> Res<()> {
        self.block(|p| p.style_prop(style))
    }

    /// `key value` or `key: value`.
    fn style_prop(&mut self, style: &mut StyleProps) -> Res<()> {
        let span = self.span();
        let key = self.ident("a style property")?;
        self.eat(&Tok::Colon);
        let value = self.value()?;
        style.0.push((key, value, span));
        Ok(())
    }

    /// One value: `person`, `10%`, `#ff00aa`, `tech:nextjs`, `'text'`.
    fn value(&mut self) -> Res<String> {
        match self.next() {
            Tok::Ident(mut s) => {
                // `tech:nextjs`
                while *self.peek() == Tok::Colon && matches!(self.peek_at(1), Tok::Ident(_)) {
                    self.next();
                    if let Tok::Ident(more) = self.next() {
                        s.push(':');
                        s.push_str(&more);
                    }
                }
                Ok(s)
            }
            Tok::Num(s) | Tok::Str(s) | Tok::Raw(s) => Ok(s),
            Tok::Hash(s) => Ok(format!("#{s}")),
            _ => {
                self.at -= 1;
                self.unexpected("a value")
            }
        }
    }

    // ----------------------------------------------------------- model --

    fn reference(&mut self) -> Res<Ref> {
        let span = self.span();
        let mut parts = vec![self.ident("an element name")?];
        let mut spans = vec![span];
        // A dot after a space is not part of the name: `a .uses b`.
        while *self.peek() == Tok::Dot
            && !self.tokens[self.at].spaced
            && matches!(self.peek_at(1), Tok::Ident(_))
        {
            self.next();
            spans.push(self.span());
            parts.push(self.ident("an element name")?);
        }
        Ok(Ref { parts, span, spans })
    }

    fn tags(&mut self, tags: &mut Vec<String>) {
        while let Tok::Hash(name) = self.peek().clone() {
            self.next();
            tags.push(name);
            self.eat(&Tok::Comma);
        }
    }

    /// `{ key 'value'; key ['one', 'two'] }`: a list is the key once for
    /// each of its values.
    fn metadata_block(&mut self, metadata: &mut Vec<(String, String)>) -> Res<()> {
        self.block(|p| {
            let key = p.ident("a metadata key")?;
            p.eat(&Tok::Colon);
            if p.eat(&Tok::LBracket) {
                while !p.eat(&Tok::RBracket) {
                    if *p.peek() == Tok::Eof {
                        return p.unexpected("']'");
                    }
                    metadata.push((key.clone(), p.value()?));
                    p.eat(&Tok::Comma);
                }
                return Ok(());
            }
            let value = p.value()?;
            metadata.push((key, value));
            Ok(())
        })
    }

    fn model_item(&mut self, items: &mut Vec<ModelItem>) -> Res<()> {
        match self.peek().clone() {
            Tok::Arrow | Tok::ArrowOpen | Tok::BiArrow => {
                items.push(ModelItem::Relation(self.relation(None)?));
                Ok(())
            }
            Tok::Ident(word) => {
                if word == "extend" {
                    self.next();
                    let target = self.reference()?;
                    // `extend a -> b 'title' { }`: a relationship.
                    if matches!(self.peek(), Tok::Arrow | Tok::ArrowOpen | Tok::BiArrow | Tok::Dot) {
                        items.push(ModelItem::ExtendRelation(self.relation(Some(target))?));
                        return Ok(());
                    }
                    let mut more = Box::new(ElementDef { span: target.span, ..Default::default() });
                    // Alone, it only says the element is there.
                    if *self.peek() == Tok::LBrace {
                        self.block(|p| p.element_item(&mut more))?;
                    }
                    items.push(ModelItem::Extend { target, more });
                    return Ok(());
                }
                // `instanceOf a.b`: named after the element, where it is written.
                if self.deploying && word == "instanceOf" && matches!(self.peek_at(1), Tok::Ident(_)) {
                    let kind_span = self.span();
                    self.next();
                    let of = self.reference()?;
                    let name = of.parts.last().expect("a reference has a part").clone();
                    let span = *of.spans.last().expect("a reference has a part");
                    items.push(ModelItem::Element(self.element(
                        name,
                        String::new(),
                        span,
                        kind_span,
                        Some(of),
                    )?));
                    return Ok(());
                }
                match self.peek_at(1) {
                    Tok::Eq => {
                        // name = kind 'Title'
                        let span = self.span();
                        self.next();
                        self.next();
                        let kind_span = self.span();
                        let kind = self.ident("an element kind")?;
                        // name = instanceOf a.b
                        if self.deploying && kind == "instanceOf" {
                            let of = self.reference()?;
                            let instance = self.element(word, String::new(), span, kind_span, Some(of))?;
                            items.push(ModelItem::Element(instance));
                            return Ok(());
                        }
                        items.push(ModelItem::Element(self.element(word, kind, span, kind_span, None)?));
                    }
                    Tok::Ident(_) => {
                        // kind name 'Title'
                        let kind_span = self.span();
                        self.next();
                        let span = self.span();
                        let name = self.ident("an element name")?;
                        items.push(ModelItem::Element(self.element(name, word, span, kind_span, None)?));
                    }
                    Tok::Arrow | Tok::ArrowOpen | Tok::BiArrow | Tok::Dot => {
                        let source = self.reference()?;
                        let implicit =
                            source.parts.len() == 1 && matches!(source.parts[0].as_str(), "this" | "it");
                        items.push(ModelItem::Relation(self.relation(if implicit {
                            None
                        } else {
                            Some(source)
                        })?));
                    }
                    _ => {
                        self.next();
                        return self.unexpected(&format!(
                            "'=' or '->' after '{word}' (an element is `name = kind 'Title'`, a relationship `a -> b`)"
                        ));
                    }
                }
                Ok(())
            }
            _ => self.unexpected("an element or a relationship"),
        }
    }

    fn element(
        &mut self,
        name: String,
        kind: String,
        span: Span,
        kind_span: Span,
        instance_of: Option<Ref>,
    ) -> Res<ElementDef> {
        let mut el = ElementDef { name, kind, span, kind_span, instance_of, ..Default::default() };
        let mut summary = self.words_in_order(&mut el.words);
        if el.instance_of.is_some() {
            el.words.description = summary.take();
        }
        // A fourth string is tags, as Structurizr writes them: LikeC4
        // reads it and ignores it, and so does this.
        if el.words.technology.is_some() {
            self.eat(&Tok::Comma);
            self.opt_string();
        }
        if *self.peek() == Tok::LBrace {
            self.block(|p| p.element_item(&mut el))?;
        }
        // LikeC4 takes a nonempty positional summary before one in the body.
        if let Some(text) = summary.filter(|text| !text.is_empty()) {
            el.words.summary = Some(text);
        }
        el.end = self.last_line();
        Ok(el)
    }

    fn element_item(&mut self, el: &mut ElementDef) -> Res<()> {
        if matches!(self.peek(), Tok::Hash(_)) {
            self.tags(&mut el.tags);
            return Ok(());
        }
        if let Tok::Ident(word) = self.peek().clone() {
            // Look through an optional colon before deciding whether this
            // is a property or a child named, for example, `link`.
            let value = if *self.peek_at(1) == Tok::Colon { 2 } else { 1 };
            let after = self.peek_at(value);
            if self.at_words() && matches!(after, Tok::Str(_)) {
                el.said.push((word.clone(), self.span()));
                return self.words_prop(&mut el.words);
            }
            match (word.as_str(), after) {
                ("style", Tok::LBrace) => {
                    self.next();
                    return self.style_block(&mut el.style);
                }
                ("metadata", Tok::LBrace) => {
                    self.next();
                    return self.metadata_block(&mut el.metadata);
                }
                // The description, kept in a file of its own.
                ("descriptionFile", Tok::Raw(_) | Tok::Str(_)) => {
                    el.description_file = Some(self.description_file()?);
                    return Ok(());
                }
                ("link", Tok::Raw(_) | Tok::Str(_)) => {
                    el.links.push(self.link()?);
                    return Ok(());
                }
                ("icon", Tok::Ident(_) | Tok::Raw(_) | Tok::Str(_))
                    if !matches!(self.peek_at(value + 1), Tok::Eq) =>
                {
                    return self.style_prop(&mut el.style);
                }
                _ => {}
            }
        }
        self.model_item(&mut el.items)
    }

    /// From the arrow on: `-> target 'title' 'description' 'technology'
    /// #tags { ... }`.
    fn relation(&mut self, source: Option<Ref>) -> Res<RelationDef> {
        let span = source.as_ref().map(|s| s.span).unwrap_or(self.span());
        let mut both = false;
        let kind = match self.next() {
            Tok::Arrow => None,
            Tok::BiArrow => {
                both = true;
                None
            }
            Tok::ArrowOpen => {
                let kind = self.ident("a relationship kind")?;
                // `-[kind]->`, or `-[kind]<->` for one going both ways.
                if self.eat(&Tok::RBracket) {
                    self.expect(Tok::BiArrow)?;
                    both = true;
                } else {
                    self.expect(Tok::ArrowClose)?;
                }
                Some(kind)
            }
            Tok::Dot => {
                // `a .uses b`
                Some(self.ident("a relationship kind")?)
            }
            _ => {
                self.at -= 1;
                return self.unexpected("'->'");
            }
        };
        let target = self.reference()?;
        let mut rel = RelationDef { source, target, kind, span, both, ..Default::default() };
        rel.words.description = self.words_in_order(&mut rel.words);
        rel.named = rel.words.title.clone();
        self.tags(&mut rel.tags);
        if *self.peek() == Tok::LBrace {
            self.block(|p| {
                if matches!(p.peek(), Tok::Hash(_)) {
                    p.tags(&mut rel.tags);
                    return Ok(());
                }
                let word = match p.peek() {
                    Tok::Ident(word) => word.clone(),
                    _ => return p.unexpected("a relationship property"),
                };
                match word.as_str() {
                    "style" if *p.peek_at(1) == Tok::LBrace => {
                        p.next();
                        p.style_block(&mut rel.style)
                    }
                    "metadata" if *p.peek_at(1) == Tok::LBrace => {
                        p.next();
                        p.metadata_block(&mut rel.metadata)
                    }
                    "link" => {
                        rel.links.push(p.link()?);
                        Ok(())
                    }
                    "descriptionFile" => {
                        rel.description_file = Some(p.description_file()?);
                        Ok(())
                    }
                    _ if p.at_words() => {
                        rel.said.push((word.clone(), p.span()));
                        p.words_prop(&mut rel.words)
                    }
                    // `line dotted`, `color red`, `head diamond`, `navigateTo view`
                    _ => p.style_prop(&mut rel.style),
                }
            })?;
        }
        Ok(rel)
    }

    // ----------------------------------------------------------- views --

    fn views_item(&mut self) -> Res<()> {
        let span = self.span();
        if self.eat_word("style") {
            let rule = self.style_rule()?;
            self.out.views_blocks.last_mut().expect("inside a views block").styles.push(rule);
            return Ok(());
        }
        if self.eat_word("global") {
            let rule = self.global_rule()?;
            self.out.views_blocks.last_mut().expect("inside a views block").styles.push(rule);
            return Ok(());
        }
        // Where this block's folder comes among the others.
        if self.is_word("order") && matches!(self.peek_at(1), Tok::Num(_)) {
            self.warn_here("'order' is not supported yet; views are listed in the order they are written.");
            self.next();
            self.next();
            return Ok(());
        }
        let deployment = self.eat_word("deployment");
        let dynamic = !deployment && self.eat_word("dynamic");
        if !self.eat_word("view") {
            return self.unexpected("'view'");
        }
        let mut view = ViewDef { span, block: self.out.views_blocks.len() - 1, ..ViewDef::default() };
        if deployment {
            view.kind = ViewKind::Deployment;
            view.id = Some(self.ident("a name for this deployment view")?);
        } else if dynamic {
            view.kind = ViewKind::Dynamic { sequence: false };
            view.id = Some(self.ident("a name for this dynamic view")?);
        } else {
            if matches!(self.peek(), Tok::Ident(w) if !matches!(w.as_str(), "of" | "extends" | "view")) {
                view.id = Some(self.ident("a view name")?);
            }
            if self.eat_word("of") {
                view.of = Some(self.reference()?);
            } else if self.eat_word("extends") {
                let at = self.span();
                view.extends = Some((self.ident("the view to extend")?, at));
            }
        }
        if *self.peek() == Tok::LBrace {
            view.has_body = true;
            self.block(|p| match view.kind {
                ViewKind::Deployment => p.deployment_item(&mut view),
                ViewKind::Dynamic { .. } => p.dynamic_item(&mut view),
                ViewKind::Element => p.view_item(&mut view),
            })?;
        }
        view.end = self.last_line();
        self.out.views.push(view);
        Ok(())
    }

    fn view_item(&mut self, view: &mut ViewDef) -> Res<()> {
        if matches!(self.peek(), Tok::Hash(_)) {
            self.tags(&mut view.tags);
            return Ok(());
        }
        let span = self.span();
        let word = self.ident("'include', 'exclude', 'title', 'style' or 'autoLayout'")?;
        match word.as_str() {
            "title" | "description" => {
                self.eat(&Tok::Colon);
                let value = self.text("a string")?;
                if word == "title" {
                    // As LikeC4 reads a title, for the folders in it.
                    let token = &self.tokens[self.at - 1];
                    view.title = Some(match &token.slashes_kept {
                        Some(kept) => kept.clone(),
                        None if token.markdown => unescaped(&value.to_string()),
                        None => value.to_string(),
                    });
                } else {
                    view.description = Some(value);
                }
            }
            "descriptionFile" => {
                self.at -= 1;
                view.description_file = Some(self.description_file()?);
            }
            "link" => {
                self.at -= 1;
                view.links.push(self.link()?);
            }
            // `group 'Title' { color amber; include a, b }`: a frame
            // around what it includes.
            "group" => {
                let group = self.group()?;
                view.rules.push(group);
            }
            // Where this view comes among the others in its folder.
            "order" if matches!(self.peek(), Tok::Num(_)) => {
                self.warn(
                    span,
                    "'order' is not supported yet; views are listed in the order they are written.",
                );
                self.next();
            }
            // `rank same { a, b }`: which row things are put in.
            "rank" => {
                let rule = self.rank_rule()?;
                view.rules.push(rule);
            }
            "routing" => {
                self.eat(&Tok::Colon);
                let at = self.span();
                let how = self.ident("'spline' or 'ortho'")?;
                match how.as_str() {
                    "spline" => {}
                    "ortho" => self.warn(at, ORTHO),
                    _ => return self.fail(at, format!("Unknown routing '{how}': use spline or ortho.")),
                }
            }
            "include" => {
                let predicates = self.predicates()?;
                view.rules.push(ViewRule::Include(predicates));
            }
            "exclude" => {
                let predicates = self.predicates()?;
                view.rules.push(ViewRule::Exclude(predicates));
            }
            "style" => {
                let rule = self.style_rule()?;
                view.rules.push(rule);
            }
            "global" => {
                let rule = self.global_rule()?;
                view.rules.push(rule);
            }
            "autoLayout" => {
                let rule = self.auto_layout()?;
                view.rules.push(rule);
            }
            _ => {
                return self.fail(
                    span,
                    format!(
                        "Expected 'include', 'exclude', 'title', 'style' or 'autoLayout', found '{word}'."
                    ),
                );
            }
        }
        Ok(())
    }

    /// From after the word `rank`: which row, and what is put in it.
    fn rank_rule(&mut self) -> Res<ViewRule> {
        let at = self.span();
        let rank = if *self.peek() == Tok::LBrace {
            Rank::Same
        } else {
            let how = self.ident(&any_of(Rank::NAMES, "'"))?;
            match Rank::parse(&how) {
                Some(rank) => rank,
                None => {
                    return self.fail(at, format!("Unknown rank '{how}': use {}.", any_of(Rank::NAMES, "")));
                }
            }
        };
        self.expect(Tok::LBrace)?;
        let mut targets = Vec::new();
        while *self.peek() != Tok::RBrace {
            targets.push(self.element_expr()?);
            self.eat(&Tok::Comma);
        }
        self.next();
        Ok(ViewRule::Rank { rank, targets })
    }

    /// From after the word `autoLayout`: the direction, then, if it says,
    /// how far apart things are.
    fn auto_layout(&mut self) -> Res<ViewRule> {
        let at = self.span();
        let dir = self.ident("a direction")?;
        let Some(direction) = Direction::parse(&dir) else {
            return self
                .fail(at, format!("Unknown direction '{dir}': use {}.", any_of(Direction::NAMES, "")));
        };
        // Then, if it says: how far apart rows are, how far apart the
        // boxes in a row, and how far a box is from what is around it.
        let mut gaps = [None, None, None];
        for gap in &mut gaps {
            if let Tok::Num(text) = self.peek().clone() {
                let at = self.span();
                self.next();
                match text.parse::<f64>() {
                    // LikeC4 uses zero to leave this gap at its default.
                    Ok(0.0) => {}
                    Ok(n) if n > 0.0 && n <= 2000.0 => *gap = Some(n),
                    _ => {
                        return self.fail(
                            at,
                            format!("'{text}' is not a distance: use a number of pixels, like 120."),
                        );
                    }
                }
            }
        }
        if gaps[2].is_some() {
            self.warn(
                self.tokens[self.at - 1].span,
                "A third distance in 'autoLayout' (between a box and what is around it) is not supported yet; it is ignored.",
            );
        }
        // Lines here are always curves.
        if self.is_word("ortho") {
            self.warn_here(ORTHO);
        }
        if self.is_word("ortho") || self.is_word("spline") {
            self.next();
        }
        Ok(ViewRule::AutoLayout { direction, rank_gap: gaps[0], node_gap: gaps[1] })
    }

    /// A warning: something LikeC4 reads that is not drawn here yet.
    fn warn_here(&mut self, message: &str) {
        self.warn(self.span(), message);
    }

    fn warn(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(Problem::warning(span, message));
    }

    /// From after the word `group`: its title, then its own looks and
    /// the rules that say what is in it.
    fn group(&mut self) -> Res<ViewRule> {
        let mut title = self.opt_string();
        let mut style = StyleProps::default();
        let mut rules = Vec::new();
        self.block(|p| {
            let at = p.span();
            let word = p.ident("'include', 'exclude' or 'group'")?;
            match word.as_str() {
                "include" => rules.push(ViewRule::Include(p.predicates()?)),
                "exclude" => rules.push(ViewRule::Exclude(p.predicates()?)),
                "group" => rules.push(p.group()?),
                "global" => rules.push(p.global_rule()?),
                "title" => {
                    p.eat(&Tok::Colon);
                    title = Some(p.string("a string")?);
                }
                "color" | "border" | "opacity" | "multiple" | "size" | "padding" | "textSize" => {
                    p.eat(&Tok::Colon);
                    style.0.push((word, p.value()?, at));
                }
                _ => return p.fail(at, format!("Expected 'include', 'exclude' or 'group', found '{word}'.")),
            }
            Ok(())
        })?;
        Ok(ViewRule::Group { title, style, rules })
    }

    /// `opt 'if not cached' { ... }`, `loop`, `alt`, `try`/`catch`,
    /// `parallel`: steps that happen only sometimes, more than once or at
    /// once, and whatever blocks are written among them. What could be
    /// read of one that has a mistake in it is kept.
    fn flow_block(&mut self, out: &mut Vec<StepItem>) -> Res<()> {
        let span = self.span();
        let word = match self.next() {
            Tok::Ident(word) => StepWord::parse(&word),
            _ => None,
        }
        .expect("a flow block starts with its word");
        let title = self.opt_string();
        let mut items = Vec::new();
        let result = self.block(|p| p.step_item(&mut items));
        out.push(StepItem::Block(StepBlock { word, title, items, span }));
        result
    }

    /// A step, a chain of them, or a block of them.
    fn step_item(&mut self, out: &mut Vec<StepItem>) -> Res<()> {
        if self.starts_flow_block() {
            return self.flow_block(out);
        }
        if self.starts_step() {
            let mut steps = Vec::new();
            let result = self.steps(&mut steps);
            out.extend(steps.into_iter().map(|s| StepItem::One(Box::new(s))));
            return result;
        }
        self.unexpected("a step, like 'a -> b'")
    }

    fn starts_flow_block(&self) -> bool {
        matches!(self.peek(), Tok::Ident(w) if StepWord::parse(w).is_some())
            && (matches!(self.peek_at(1), Tok::LBrace)
                || (matches!(self.peek_at(1), Tok::Str(_)) && matches!(self.peek_at(2), Tok::LBrace)))
    }

    fn starts_step(&self) -> bool {
        matches!(self.peek(), Tok::Ident(_))
            && matches!(self.peek_at(1), Tok::Arrow | Tok::BackArrow | Tok::ArrowOpen | Tok::Dot)
    }

    /// What a deployment view holds: `includeAncestors`, and the same
    /// rules as any view, about deployment nodes and instances.
    fn deployment_item(&mut self, view: &mut ViewDef) -> Res<()> {
        if self.is_word("includeAncestors") {
            self.next();
            self.eat(&Tok::Colon);
            let at = self.span();
            let value = self.ident("'true' or 'false'")?;
            view.include_ancestors = match value.as_str() {
                "true" => true,
                "false" => false,
                _ => {
                    return self
                        .fail(at, format!("'{value}' is not true or false: write 'includeAncestors true'."));
                }
            };
            return Ok(());
        }
        self.view_item(view)
    }

    /// What a dynamic view holds: steps, and the same `title`, `include`,
    /// `style` and `autoLayout` as any view.
    fn dynamic_item(&mut self, view: &mut ViewDef) -> Res<()> {
        if self.starts_step() || self.starts_flow_block() {
            return self.step_item(&mut view.steps);
        }
        if self.is_word("variant") {
            self.next();
            let at = self.span();
            let variant = self.ident(&any_of(Variant::NAMES, "'"))?;
            let Some(how) = Variant::parse(&variant) else {
                return self
                    .fail(at, format!("Unknown variant '{variant}': use {}.", any_of(Variant::NAMES, "")));
            };
            view.kind = ViewKind::Dynamic { sequence: how == Variant::Sequence };
            return Ok(());
        }
        self.view_item(view)
    }

    /// `a -> b 'title'`, and on along a chain: `a -> b -> c`.
    fn steps(&mut self, out: &mut Vec<StepDef>) -> Res<()> {
        let mut from = self.reference()?;
        loop {
            let span = from.span;
            let (kind, backward) = match self.next() {
                Tok::Arrow => (None, false),
                Tok::BackArrow => (None, true),
                Tok::ArrowOpen => {
                    let kind = self.ident("a relationship kind")?;
                    self.expect(Tok::ArrowClose)?;
                    (Some(kind), false)
                }
                // `a .uses b`
                Tok::Dot => (Some(self.ident("a relationship kind")?), false),
                _ => {
                    self.at -= 1;
                    return self.unexpected("'->' or '<-'");
                }
            };
            let to = self.reference()?;
            let (source, target) = if backward { (to.clone(), from) } else { (from, to.clone()) };
            let mut step = StepDef { source, target, backward, kind, span, ..Default::default() };
            step.title = self.opt_string();
            if step.title.is_some() {
                self.eat(&Tok::Comma);
                step.technology = self.opt_string();
            }
            let mut tags = Vec::new();
            self.tags(&mut tags);
            if *self.peek() == Tok::LBrace {
                self.block(|p| {
                    if matches!(p.peek(), Tok::Hash(_)) {
                        p.tags(&mut tags);
                        return Ok(());
                    }
                    let word = match p.peek() {
                        Tok::Ident(word) => word.clone(),
                        _ => return p.unexpected("a step property"),
                    };
                    match word.as_str() {
                        "style" if *p.peek_at(1) == Tok::LBrace => {
                            p.next();
                            p.style_block(&mut step.style)
                        }
                        "metadata" if *p.peek_at(1) == Tok::LBrace => {
                            p.next();
                            p.metadata_block(&mut step.metadata)
                        }
                        "title" | "description" | "technology" | "notes" | "notation" => {
                            p.next();
                            p.eat(&Tok::Colon);
                            let value = p.text("a string")?;
                            match word.as_str() {
                                "title" => step.title = Some(value.to_string()),
                                "technology" => step.technology = Some(value.to_string()),
                                "notes" => step.notes = Some(value),
                                "description" => step.description = Some(value),
                                _ => {}
                            }
                            Ok(())
                        }
                        _ => p.style_prop(&mut step.style),
                    }
                })?;
            }
            out.push(step);
            let dot_kind = *self.peek() == Tok::Dot && self.tokens[self.at].spaced;
            if !(dot_kind || matches!(self.peek(), Tok::Arrow | Tok::BackArrow | Tok::ArrowOpen)) {
                return Ok(());
            }
            from = to;
        }
    }

    /// `style a, b.* { color muted }`
    fn style_rule(&mut self) -> Res<ViewRule> {
        let mut targets = vec![self.element_expr()?];
        while self.eat(&Tok::Comma) {
            if *self.peek() == Tok::LBrace {
                break;
            }
            targets.push(self.element_expr()?);
        }
        let mut style = StyleProps::default();
        self.style_block(&mut style)?;
        Ok(ViewRule::Style { targets, style })
    }

    fn predicates(&mut self) -> Res<Vec<Predicate>> {
        let mut out = vec![self.predicate()?];
        while self.eat(&Tok::Comma) {
            // A trailing comma is fine: what follows is the next rule.
            let starts_predicate = match self.peek() {
                Tok::Star | Tok::Arrow | Tok::ArrowOpen => true,
                Tok::Ident(word) => {
                    !matches!(
                        word.as_str(),
                        "include" | "exclude" | "style" | "autoLayout" | "title" | "description" | "global"
                    ) || *self.peek_at(1) == Tok::Dot
                }
                _ => false,
            };
            if !starts_predicate {
                break;
            }
            out.push(self.predicate()?);
        }
        Ok(out)
    }

    /// What comes after a relationship predicate: `where ...`, and
    /// `with { ... }`. `kind`: the one its arrow named, `-[kind]->`, which
    /// is a condition like any other.
    fn relation_predicate(&mut self, rel: RelExpr, kind: Option<String>) -> Res<Predicate> {
        let mut cond = self.opt_where()?;
        if let Some(name) = kind {
            let of_kind = Condition::Kind { of: Whose::Own, name, eq: true };
            cond = Some(match cond {
                Some(more) => Condition::And(Box::new(of_kind), Box::new(more)),
                None => of_kind,
            });
        }
        let mut with = StyleProps::default();
        let mut description = None;
        if self.is_word("with") && *self.peek_at(1) == Tok::LBrace {
            self.next();
            self.block(|p| {
                if p.eat_word("description") {
                    p.eat(&Tok::Colon);
                    description = Some(p.text("a string")?);
                    Ok(())
                } else {
                    p.style_prop(&mut with)
                }
            })?;
        }
        Ok(Predicate::Relation(rel, cond, with, description))
    }

    /// The arrow of a relationship predicate, if one is next: whether it
    /// was there, and the kind it named (`-[kind]->`, or `.kind`).
    fn predicate_arrow(&mut self) -> Res<Option<Option<String>>> {
        if self.eat(&Tok::Arrow) || self.eat(&Tok::BiArrow) {
            return Ok(Some(None));
        }
        if self.eat(&Tok::ArrowOpen) {
            let kind = self.ident("a relationship kind")?;
            self.expect(Tok::ArrowClose)?;
            return Ok(Some(Some(kind)));
        }
        // `a .kind b`: the dot stands apart from the name before it.
        if *self.peek() == Tok::Dot && self.tokens[self.at].spaced && matches!(self.peek_at(1), Tok::Ident(_))
        {
            self.next();
            return Ok(Some(Some(self.ident("a relationship kind")?)));
        }
        Ok(None)
    }

    fn predicate(&mut self) -> Res<Predicate> {
        if matches!(self.peek(), Tok::Arrow | Tok::ArrowOpen)
            && let Some(kind) = self.predicate_arrow()?
        {
            let expr = self.element_expr()?;
            let rel = if self.eat(&Tok::Arrow) { RelExpr::InOut(expr) } else { RelExpr::Incoming(expr) };
            return self.relation_predicate(rel, kind);
        }
        let expr = self.element_expr()?;
        if let Some(kind) = self.predicate_arrow()? {
            let starts_expr = match self.peek() {
                Tok::Star => true,
                Tok::Ident(word) => !matches!(
                    word.as_str(),
                    "include" | "exclude" | "style" | "autoLayout" | "where" | "with"
                ),
                _ => false,
            };
            // `a ->` ends at the end of the line.
            let same_line = self.tokens[self.at].span.line == self.tokens[self.at - 1].span.line;
            let rel = if starts_expr && same_line {
                RelExpr::Direct(expr, self.element_expr()?)
            } else {
                RelExpr::Outgoing(expr)
            };
            return self.relation_predicate(rel, kind);
        }
        let at = self.span();
        let cond = self.opt_where()?;
        if cond.as_ref().is_some_and(Condition::names_an_end) {
            return self.fail(
                at,
                "'source.' and 'target.' ask about a relationship's ends: use them after a relationship, like '-> a where source.kind is x'.",
            );
        }
        let mut with = StyleProps::default();
        if self.eat_word("with") {
            self.block(|p| p.style_prop(&mut with))?;
        }
        Ok(Predicate::Element { expr, cond, with })
    }

    /// `where kind is service and (tag is #a or tag is not #b)`
    fn opt_where(&mut self) -> Res<Option<Condition>> {
        if self.eat_word("where") { Ok(Some(self.cond_or(None)?)) } else { Ok(None) }
    }

    fn cond_or(&mut self, negation: Option<Span>) -> Res<Condition> {
        let mut left = self.cond_and(negation)?;
        while self.eat_word("or") {
            left = Condition::Or(Box::new(left), Box::new(self.cond_and(None)?));
        }
        Ok(left)
    }

    fn cond_and(&mut self, negation: Option<Span>) -> Res<Condition> {
        let mut left = self.cond_not()?;
        if let Some(at) = negation
            && (self.is_word("and") || self.is_word("or"))
        {
            let op = if self.is_word("and") { "and" } else { "or" };
            self.warn(at, format!("'not A {op} B' means 'not (A {op} B)'. Write '(not A) {op} B' to negate only the first test."));
        }
        while self.eat_word("and") {
            left = Condition::And(Box::new(left), Box::new(self.cond_not()?));
        }
        Ok(left)
    }

    fn cond_not(&mut self) -> Res<Condition> {
        let at = self.span();
        if self.eat_word("not") {
            return Ok(Condition::Not(Box::new(self.cond_or(Some(at))?)));
        }
        if self.eat(&Tok::LParen) {
            let inner = self.cond_or(None)?;
            self.expect(Tok::RParen)?;
            return Ok(inner);
        }
        let mut word = self.ident("'kind', 'tag' or 'metadata'")?;
        let mut of = Whose::Own;
        if matches!(word.as_str(), "source" | "target") && self.eat(&Tok::Dot) {
            of = if word == "source" { Whose::Source } else { Whose::Target };
            word = self.ident("'kind', 'tag' or 'metadata'")?;
        }
        match word.as_str() {
            "kind" => {
                let eq = self.cond_is()?;
                Ok(Condition::Kind { of, name: self.ident("a kind")?, eq })
            }
            "tag" => {
                let eq = self.cond_is()?;
                match self.next() {
                    Tok::Hash(name) => Ok(Condition::Tag { of, name, eq }),
                    _ => {
                        self.at -= 1;
                        self.unexpected("a tag, like '#next'")
                    }
                }
            }
            "metadata" => {
                self.expect(Tok::Dot)?;
                let key = self.ident("a metadata key")?;
                // Alone, it asks whether the key is there at all.
                if !(self.is_word("is") || matches!(self.peek(), Tok::Eq | Tok::Ne)) {
                    return Ok(Condition::Metadata { of, key, value: None, eq: true });
                }
                let eq = self.cond_is()?;
                Ok(Condition::Metadata { of, key, value: Some(self.value()?), eq })
            }
            _ => self.fail(
                at,
                format!("Expected 'kind', 'tag' or 'metadata' in a 'where' condition, found '{word}'."),
            ),
        }
    }

    /// `is`, `is not`, `==`, `!=`, `!==`: whether it asks for equal.
    fn cond_is(&mut self) -> Res<bool> {
        if self.eat_word("is") {
            Ok(!self.eat_word("not"))
        } else if self.eat(&Tok::Eq) {
            Ok(true)
        } else if self.eat(&Tok::Ne) {
            Ok(false)
        } else {
            self.unexpected("'is' or 'is not'")
        }
    }

    // ---------------------------------------------------------- global --

    /// Inside `global { }`: rules with a name, for views to ask for.
    fn global_item(&mut self) -> Res<()> {
        let span = self.span();
        let word = self.ident("'style', 'styleGroup' or 'predicateGroup'")?;
        let mut rules = Vec::new();
        let (name, kind) = match word.as_str() {
            "style" => {
                let name = self.ident("a name for this style")?;
                rules.push(self.style_rule()?);
                (name, GlobalKind::Style)
            }
            "styleGroup" => {
                let name = self.ident("a name for this group of styles")?;
                self.block(|p| {
                    if !p.eat_word("style") {
                        return p.unexpected("'style'");
                    }
                    rules.push(p.style_rule()?);
                    Ok(())
                })?;
                (name, GlobalKind::Style)
            }
            "predicateGroup" | "dynamicPredicateGroup" => {
                let name = self.ident("a name for this group of predicates")?;
                self.block(|p| {
                    let at = p.span();
                    let word = p.ident("'include' or 'exclude'")?;
                    match word.as_str() {
                        "include" => rules.push(ViewRule::Include(p.predicates()?)),
                        "exclude" => rules.push(ViewRule::Exclude(p.predicates()?)),
                        _ => return p.fail(at, format!("Expected 'include' or 'exclude', found '{word}'.")),
                    }
                    Ok(())
                })?;
                (name, GlobalKind::Predicate)
            }
            _ => {
                return self.fail(
                    span,
                    format!("Expected 'style', 'styleGroup' or 'predicateGroup', found '{word}'."),
                );
            }
        };
        self.out.globals.push(GlobalDef { name, span, kind, rules });
        Ok(())
    }

    /// In a view, after `global`: `style name` or `predicate name`.
    fn global_rule(&mut self) -> Res<ViewRule> {
        let at = self.span();
        let what = self.ident("'style' or 'predicate'")?;
        if !matches!(what.as_str(), "style" | "predicate") {
            return self.fail(at, format!("Expected 'style' or 'predicate' after 'global', found '{what}'."));
        }
        let span = self.span();
        let name = self.ident("the name a 'global' block gave it")?;
        let kind = if what == "style" { GlobalKind::Style } else { GlobalKind::Predicate };
        Ok(ViewRule::Global { name, kind, span })
    }

    fn element_expr(&mut self) -> Res<ElementExpr> {
        if self.eat(&Tok::Star) {
            return Ok(ElementExpr::Wildcard);
        }
        // element.kind = x, element.tag != #x
        if self.is_word("element")
            && *self.peek_at(1) == Tok::Dot
            && matches!(self.peek_at(2), Tok::Ident(w) if w == "kind" || w == "tag")
            && matches!(self.peek_at(3), Tok::Eq | Tok::Ne)
        {
            self.next();
            self.next();
            let what = self.ident("'kind' or 'tag'")?;
            let eq = self.next() == Tok::Eq;
            return Ok(if what == "kind" {
                ElementExpr::Kind { name: self.ident("an element kind")?, eq }
            } else {
                match self.next() {
                    Tok::Hash(name) => ElementExpr::Tag { name, eq },
                    _ => {
                        self.at -= 1;
                        return self.unexpected("a tag, like '#next'");
                    }
                }
            });
        }
        let reference = self.reference()?;
        if *self.peek() == Tok::Dot && !self.tokens[self.at].spaced {
            if *self.peek_at(1) == Tok::Star {
                self.next();
                self.next();
                // `.**` is two stars with nothing between them.
                if *self.peek() == Tok::Star && !self.tokens[self.at].spaced {
                    self.next();
                    return Ok(ElementExpr::Descendants(reference));
                }
                return Ok(ElementExpr::Children(reference));
            }
            return self.unexpected("an element name or '*' after '.'");
        }
        // `a._`: lexed as part of the name.
        if reference.parts.len() > 1 && reference.parts.last().is_some_and(|p| p == "_") {
            let (mut parts, mut spans) = (reference.parts.clone(), reference.spans.clone());
            parts.pop();
            spans.pop();
            return Ok(ElementExpr::Expanded(Ref { parts, span: reference.span, spans }));
        }
        Ok(ElementExpr::Ref(reference))
    }
}

#[cfg(test)]
#[path = "../tests/parser.rs"]
mod tests;
