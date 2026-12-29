//! A named proposal. The contents stay separate even if a block is incomplete.

use super::{DiffDef, ModelItem, Parser, Removal, Res, Span, Tok};

impl Parser {
    pub(super) fn previous_end(&self) -> Span {
        self.tokens[self.at - 1].end
    }

    pub(super) fn model_item(&mut self, items: &mut Vec<ModelItem>) -> Res<()> {
        let start = self.span();
        self.read_model_item(items)?;
        let key = match items.last().expect("parsed an item") {
            ModelItem::Element(el) => el.span,
            ModelItem::Relation(r) | ModelItem::ExtendRelation(r) => r.span,
            ModelItem::Extend { target, .. } => target.span,
        };
        self.out.declarations.push((key, start..self.previous_end()));
        Ok(())
    }

    pub(super) fn diff(&mut self) -> Res<()> {
        let start = self.span();
        self.next();
        let mut diff = DiffDef { span: self.span(), id: self.ident("a diff name")?, ..Default::default() };
        diff.words.title = self.opt_string();
        let before = self.errors.len();
        let result = self.block(|p| {
            if p.is_word("title") || p.is_word("description") {
                p.words_prop(&mut diff.words)
            } else if p.eat_word("remove") {
                p.block(|p| {
                    diff.remove.push(p.removal()?);
                    Ok(())
                })
            } else if p.eat_word("add") {
                let open = p.span();
                p.block(|p| p.model_item(&mut diff.add))?;
                diff.promoted.push(("model", open..p.previous_end()));
                Ok(())
            } else if p.eat_word("views") {
                let open = p.span();
                p.block(|p| {
                    if !p.is_word("dynamic") {
                        return p.unexpected("a dynamic view");
                    }
                    diff.views.push(p.view_def(0)?);
                    Ok(())
                })?;
                diff.promoted.push(("views", open..p.previous_end()));
                Ok(())
            } else {
                p.unexpected("'title', 'description', 'remove', 'add' or 'views'")
            }
        });
        diff.complete = result.is_ok() && before == self.errors.len();
        diff.block = start..self.previous_end();
        self.out.diffs.push(diff);
        result
    }

    fn removal(&mut self) -> Res<Removal> {
        let source = self.reference()?;
        if !matches!(self.peek(), Tok::Arrow | Tok::ArrowOpen | Tok::BiArrow | Tok::Dot) {
            return Ok(Removal::Element(source));
        }
        let (kind, both) = self.connector()?;
        let target = self.reference()?;
        Ok(Removal::Relation { source, target, kind, both, title: self.opt_string().unwrap_or_default() })
    }
}
