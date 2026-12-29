//! View headers shared by ordinary views and proposal-specific dynamic views.
use super::{Parser, Res, Tok, ViewDef, ViewKind};

impl Parser {
    pub(super) fn views_item(&mut self) -> Res<()> {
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
            self.warn_here("Put 'order' inside each view to set its position in the folder.");
            self.next();
            self.next();
            return Ok(());
        }
        let view = self.view_def(self.out.views_blocks.len() - 1)?;
        self.out.views.push(view);
        Ok(())
    }

    pub(super) fn view_order(&mut self, view: &mut ViewDef) -> Res<()> {
        let at = self.span();
        let Tok::Num(text) = self.peek() else { return self.unexpected("a non-negative integer") };
        // LikeC4 reads the first order and uses JavaScript safe integers.
        let Ok(n @ 0..=9_007_199_254_740_991) = text.parse::<u64>() else {
            return self.fail(at, "View order must be an integer from 0 to 9007199254740991.");
        };
        self.next();
        view.order.get_or_insert(n);
        Ok(())
    }

    pub(super) fn view_def(&mut self, block: usize) -> Res<ViewDef> {
        let span = self.span();
        let deployment = self.eat_word("deployment");
        let dynamic = !deployment && self.eat_word("dynamic");
        if !self.eat_word("view") {
            return self.unexpected("'view'");
        }
        let mut view = ViewDef { span, block, ..ViewDef::default() };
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
        Ok(view)
    }
}
