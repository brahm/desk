// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look of the selected objects and the styles of objects (OBJ-37,
//! MOD-04).

use desk_model::{
    Fill, ModelError, Object, ObjectKind, ObjectShadow, ObjectStyleKind, ShadowKind, Story,
};

use super::TextEditor;
use super::object_info::styled;
use super::object_inserts::default_style;
use super::objects::refresh_contour;

impl TextEditor {
    /// Keeps the values of a shadow for the next object that takes one of
    /// its kind, as Pages 16.0 does until the document closes (D-171).
    pub fn keep_shadow(&self, shadow: ObjectShadow) {
        let shadows = &mut self.state.borrow_mut().shadows;
        shadows.retain(|kept| kept.kind.index() != shadow.kind.index());
        shadows.push(shadow);
    }

    /// The shadow of a kind with the values last chosen in this document.
    pub fn kept_shadow(&self, kind: ShadowKind) -> ObjectShadow {
        let shadows = &self.state.borrow().shadows;
        let kept = shadows.iter().find(|s| s.kind.index() == kind.index());
        kept.copied().unwrap_or(ObjectShadow::of_kind(kind))
    }

    /// The shadow last chosen in this document, or the one that a new shadow
    /// starts from.
    pub fn last_shadow(&self) -> ObjectShadow {
        let last = self.state.borrow().shadows.last().copied();
        last.unwrap_or(ObjectShadow::of_kind(ShadowKind::Drop))
    }

    /// Changes the style of the selected objects but the locked ones, and
    /// of the objects of the selected groups, as the Graphic inspector
    /// asks (OBJ-09, OBJ-10, OBJ-11). `change` learns whether the object
    /// is a line.
    pub fn style_objects(&self, name: &str, change: impl Fn(&mut desk_model::GraphicStyle, bool)) {
        fn restyle(object: &mut Object, change: &dyn Fn(&mut desk_model::GraphicStyle, bool)) {
            if let ObjectKind::Group(members) = &object.kind {
                let members: Vec<Object> = members
                    .iter()
                    .map(|m| {
                        let mut m = m.clone();
                        restyle(&mut m, change);
                        m
                    })
                    .collect();
                object.kind = ObjectKind::Group(members.into());
            } else {
                let line = matches!(&object.kind, ObjectKind::Shape(shape) if shape.is_line());
                change(&mut object.style, line);
            }
        }
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                let Some(object) = edit.document().objects().get(id).cloned() else {
                    continue;
                };
                if object.locked {
                    continue;
                }
                let mut changed = object.clone();
                restyle(&mut changed, &change);
                refresh_contour(&mut changed, &object);
                if changed != object {
                    edit.replace_object(changed)?;
                }
            }
            Ok(None)
        });
    }

    /// Gives the selected objects back the look that a new object of their
    /// kind takes: the default style of the kind (VMI-02, MOD-04). A
    /// group keeps its own.
    pub fn reapply_defaults(&self) {
        let document = self.document();
        self.set_each_object("Reapply Defaults", |object, _| {
            if matches!(object.kind, ObjectKind::Group(_)) {
                return;
            }
            if !document.give_default_style(object) {
                object.style = default_style(&object.kind);
                object.object_style = None;
            }
        });
    }

    /// Gives the selected objects of its kind the look of an object style,
    /// which they remember, and sets their text as it says (MOD-04, B-300).
    pub fn apply_object_style(&self, style: desk_model::StyleId) {
        self.arrange_objects("Object Style", |edit, ids| {
            edit.apply_object_style(ids, style)?;
            Ok(None)
        });
    }

    /// Gives the selected objects of its kind the look of an object style
    /// and leaves their text as it is: Apply Shape Style Only (B-300).
    pub fn apply_object_look(&self, style: desk_model::StyleId) {
        self.arrange_objects("Object Style", |edit, ids| {
            edit.apply_object_look(ids, style)?;
            Ok(None)
        });
    }

    /// The first selected object that object styles apply to, with its
    /// kind of styles.
    fn styled_object(&self) -> Option<(Object, ObjectStyleKind)> {
        let state = self.state.borrow();
        let document = state.editor.document();
        styled(document, &state.objects).map(|(object, kind)| (object.clone(), kind))
    }

    /// Gives the style of the selected object its look, and so the look
    /// of the other objects that still look as the style did: Update
    /// Style (MOD-04).
    pub fn update_object_style(&self) {
        if let Some(style) = self.current_object_style() {
            self.redefine_object_style(style);
        }
    }

    /// The style that the selected object took, if any.
    pub fn current_object_style(&self) -> Option<desk_model::StyleId> {
        self.styled_object().and_then(|(o, _)| o.object_style)
    }

    /// Gives a style of the kind of the selected object the look of this,
    /// which takes it: Redefine Style from Selection of the menu of a
    /// style (PXV-48).
    pub fn redefine_object_style(&self, style: desk_model::StyleId) {
        let Some((object, _)) = self.styled_object() else {
            return;
        };
        self.arrange_objects("Update Style", |edit, _| {
            let text = edit.document().object_text(&object);
            edit.redefine_object_style(style, object.style.clone(), text)?;
            edit.apply_object_look(&[object.id], style)?;
            Ok(None)
        });
    }

    /// Makes a style of the look of the selected object, which the
    /// selected objects of its kind take (MOD-04).
    pub fn new_object_style(&self) {
        let Some((object, kind)) = self.styled_object() else {
            return;
        };
        let name = crate::i18n::tr("Style");
        self.arrange_objects("New Style", |edit, ids| {
            let text = edit.document().object_text(&object);
            let style = edit.add_object_style(kind, &name, object.style.clone(), text)?;
            edit.apply_object_look(ids, style)?;
            Ok(None)
        });
    }

    /// Moves the sample of a style to a place among those of its kind
    /// (B-300).
    pub fn move_object_style(&self, style: desk_model::StyleId, to: usize) {
        self.arrange_objects("Move", |edit, _| {
            edit.move_object_style(style, to)?;
            Ok(None)
        });
    }

    /// Makes a style like another with the colors of an image, as Create
    /// Style from Image of Numbers 16.0 (B-300): the main one fills it, and
    /// the next is that of its line. False when the image has no color.
    pub fn new_style_from_image(
        &self,
        like: desk_model::StyleId,
        picture: &desk_model::Picture,
    ) -> bool {
        let Some((main, next)) = crate::bullet_pictures::main_colors(picture) else {
            return false;
        };
        let name = crate::i18n::tr("Style");
        self.arrange_objects("New Style", |edit, _| {
            let styles = edit.document().object_styles();
            let like = styles
                .get(like)
                .cloned()
                .ok_or(ModelError::UnknownStyle(like))?;
            let mut look = like.graphic.clone();
            let filled = look.fill.is_some() || look.stroke.is_none();
            if filled {
                look.fill = Some(Fill::Color(main));
            }
            if let Some(stroke) = &mut look.stroke {
                stroke.color = if filled { next.unwrap_or(main) } else { main };
            }
            let text = like.text.as_deref().cloned();
            edit.add_object_style(like.kind, &name, look, text)?;
            Ok(None)
        });
        true
    }

    /// Makes the look of the selected object the one that new objects of
    /// its kind take, as Define Default Style of Pages (MOD-04, MOD-07):
    /// its style, when it still looks as it, or a new style of its look.
    pub fn set_default_object_style(&self) {
        let Some((object, kind)) = self.styled_object() else {
            return;
        };
        let name = crate::i18n::tr("Default");
        self.arrange_objects("Define Default Style", |edit, ids| {
            let current = edit.document().style_worn_by(&object).map(|style| style.id);
            let style = match current {
                Some(style) => style,
                None => {
                    let text = edit.document().object_text(&object);
                    let style = edit.add_object_style(kind, &name, object.style.clone(), text)?;
                    edit.apply_object_look(&ids[..1], style)?;
                    style
                }
            };
            edit.set_default_object_style(style)?;
            Ok(None)
        });
    }

    /// Makes the selected text box, or the box or the shape whose text is
    /// being edited, the appearance of the new text boxes of the document:
    /// its look, the room around its text, the place of its text, its wrap
    /// and the formatting of its text, as Format > Advanced > Set as Default
    /// Text Box Appearance of Pages 15.4 (PXV-10, NS-0320).
    pub fn set_default_text_box(&self) {
        let selection = self.selection();
        let open = match &self.state.borrow().story {
            Some(mode) => match mode.story {
                Story::TextBox(id) => Some((id, mode.page)),
                _ => None,
            },
            None => None,
        };
        if let Some((id, _)) = open {
            self.leave_story(None);
            self.select_objects(vec![id]);
        }
        if let Some((object, kind)) = self.styled_object()
            && (open.is_some() || kind == ObjectStyleKind::TextBox)
        {
            let name = crate::i18n::tr("Default");
            self.arrange_objects("Set as Default Text Box Appearance", |edit, _| {
                edit.set_default_text_box(object.id, &name)?;
                Ok(None)
            });
        }
        if let Some((id, page)) = open {
            self.edit_text_box(id, page, None);
            self.select(selection);
        }
    }

    /// Renames an object style. A name that another style of its kind has
    /// is refused, with the error.
    pub fn rename_object_style(
        &self,
        style: desk_model::StyleId,
        name: &str,
    ) -> Result<(), ModelError> {
        let mut result = Ok(());
        self.arrange_objects("Rename Style", |edit, _| {
            result = edit.rename_object_style(style, name);
            result.clone().map(|()| None)
        });
        result
    }

    /// Deletes an object style; the objects that took it keep their look.
    /// The last style of a kind stays.
    pub fn delete_object_style(&self, style: desk_model::StyleId) {
        self.arrange_objects("Delete Style", |edit, _| {
            edit.remove_object_style(style)?;
            Ok(None)
        });
    }
}
