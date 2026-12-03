use crate::launcher::button;
use nsh_core::element::pick_paths;
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;
use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;
use std::rc::Rc;
use std::{fmt, marker::PhantomData};

/// Deserializes an object without accepting Serde's positional struct syntax.
#[derive(Serialize)]
#[serde(transparent)]
pub(crate) struct Object<T>(pub(crate) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<M: MapAccess<'de>>(self, entries: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(entries)).map(Object)
            }
        }

        decoder.deserialize_map(ObjectVisitor(PhantomData))
    }
}

pub(crate) fn object_list<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Object<T>>::deserialize(decoder)?
        .into_iter()
        .map(|Object(value)| value)
        .collect())
}

pub(crate) fn file_button(
    format: &'static str,
    on_pick: impl Fn(Result<PathBuf, String>) + 'static,
) -> impl IntoElement {
    file_button_labeled(format!("选择 {format} 文件"), format, on_pick)
}

pub(crate) fn file_button_labeled(
    label: impl Into<String>,
    format: &'static str,
    on_pick: impl Fn(Result<PathBuf, String>) + 'static,
) -> impl IntoElement {
    let owner = Owner::current();
    let on_pick = Rc::new(on_pick);
    button(label.into(), move || {
        let on_pick = on_pick.clone();
        owner.run(move || {
            let request = pick_paths(
                OpenDialog::files()
                    .title(format!("选择 {format} JSON 文件"))
                    .filter(FileFilter::new(format!("{format} JSON"), ["json"])),
            );
            spawn(async move {
                match request.await {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            on_pick(Ok(path));
                        }
                    }
                    Ok(None) => (),
                    Err(error) => on_pick(Err(error)),
                }
            });
        });
    })
}
