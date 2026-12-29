//! A named proposal. The contents stay separate even if a block is incomplete.

use super::{DiffDef, Parser, Removal, Res, Tok};

impl Parser {
    pub(super) fn diff(&mut self) -> Res<()> {
        self.next();
        let mut diff = DiffDef { span: self.span(), id: self.ident("a diff name")?, ..Default::default() };
        diff.words.title = self.opt_string();
        let result = self.block(|p| {
            if p.is_word("title") || p.is_word("description") {
                p.words_prop(&mut diff.words)
            } else if p.eat_word("remove") {
                p.block(|p| {
                    diff.remove.push(p.removal()?);
                    Ok(())
                })
            } else if p.eat_word("add") {
                p.block(|p| p.model_item(&mut diff.add))
            } else if p.eat_word("views") {
                p.block(|p| {
                    if !p.is_word("dynamic") {
                        return p.unexpected("a dynamic view");
                    }
                    diff.views.push(p.view_def(0)?);
                    Ok(())
                })
            } else {
                p.unexpected("'title', 'description', 'remove', 'add' or 'views'")
            }
        });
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
