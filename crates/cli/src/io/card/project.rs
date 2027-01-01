//! A card view reads only the kept bytes. Reuse the same folder and FAT
//! readers as the standalone card commands, including their import budget.
use super::{CardSource, SourceKind, find_image_store, image::CardImage, load_card};
use crate::exit::Failure;
use sclbench_db::card::CardStore;
use std::io::{Seek, SeekFrom};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

fn error(e: impl std::fmt::Display) -> Failure {
    Failure::input(format!("S7-1500 card: {e}"))
}

fn files(root: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    if root.is_file() {
        return Ok(vec![("card.img".into(), root.to_owned())]);
    }
    let mut pending = vec![(String::new(), root.to_owned())];
    let mut files = Vec::new();
    while let Some((prefix, dir)) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| io::Error::other("non-UTF-8 card path"))?;
            let name = format!("{prefix}{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push((format!("{name}/"), entry.path()))
            } else if kind.is_file() {
                files.push((name, entry.path()))
            } else {
                return Err(io::Error::other(format!("unsupported card entry: {name}")));
            }
        }
    }
    Ok(files)
}

pub(crate) fn stored(store: CardStore) -> Result<CardSource, Failure> {
    let kind = match store.original().map_err(error)?.0.as_str() {
        "card-image" => {
            let mut reader = store.image().map_err(error)?;
            let len = reader.seek(SeekFrom::End(0)).map_err(error)?;
            reader.rewind().map_err(error)?;
            let image = CardImage::from_reader(reader, len).map_err(error)?;
            let store_prefix =
                find_image_store(&image.files()).ok_or_else(|| error("OMSSTORE missing"))?;
            SourceKind::Image {
                path: "card.img".into(),
                store_prefix,
                image,
            }
        }
        "card-folder" => {
            let files = store.files().map_err(error)?;
            let prefix = store.prefix().map_err(error)?;
            SourceKind::Stored {
                store,
                prefix,
                files,
            }
        }
        _ => return Err(error("unknown original kind")),
    };
    Ok(CardSource {
        kind,
        budget_used: 0,
    })
}

pub fn open(path: &Path) -> Result<Option<CardStore>, Failure> {
    CardStore::open(path).map_err(error)
}

pub fn import(source: &Path, project: &Path) -> Result<(), Failure> {
    if project.try_exists().map_err(error)? {
        return Err(error(format!("{} already exists", project.display())));
    }
    let prefix = if source.is_dir() {
        let root = super::find_omsstore(source).map_err(error)?;
        let relative = root.strip_prefix(source).map_err(error)?;
        relative
            .components()
            .map(|c| format!("{}/", c.as_os_str().to_string_lossy()))
            .collect::<String>()
    } else {
        CardSource::open(source)?;
        String::new()
    };
    let files = files(source).map_err(error)?;
    let temp = NamedTempFile::new_in(project.parent().unwrap_or(Path::new("."))).map_err(error)?;
    CardStore::write(temp.path(), source, &files, &prefix).map_err(error)?;
    let count = {
        let store = open(temp.path())?.ok_or_else(|| error("missing card header"))?;
        let card = load_card(&mut stored(store)?)?;
        if card.blocks.is_empty() {
            return Err(error("no supported blocks found"));
        }
        card.blocks.len()
    };
    temp.persist_noclobber(project).map_err(error)?;
    outln!(
        "{}: S7-1500 card kept, {} files, {count} blocks",
        project.display(),
        files.len()
    )
}

pub fn status(store: CardStore, json: bool, paths: bool) -> Result<(), Failure> {
    let (kind, from) = store.original().map_err(error)?;
    let card = load_card(&mut stored(store)?)?;
    if card.blocks.is_empty() {
        return Err(error("no supported blocks found"));
    }
    if json {
        let blocks: Vec<_> = card
            .blocks
            .iter()
            .map(|b| {
                serde_json::json!({
                    "kind": b.meta.kind.as_str(),
                    "id": u32::from_be_bytes(b.meta.id),
                    "number": b.meta.number,
                    "name": b.meta.name,
                    "language": b.meta.language.as_str(),
                    "networks": b.network_count()
                })
            })
            .collect();
        let mut value =
            serde_json::json!({"kind":kind,"blocks":blocks,"totals":{"blocks":blocks.len()}});
        if paths {
            value["imported_from"] = from.into()
        }
        outln!("{value}")
    } else {
        outln!("S7-1500 card ({kind}), {} blocks", card.blocks.len())?;
        if paths {
            outln!("original: {from}")?
        }
        for b in card.blocks {
            outln!(
                "{} {} {} {} {} networks",
                b.meta.kind,
                b.meta.number,
                b.meta.name,
                b.meta.language,
                b.network_count()
            )?
        }
        Ok(())
    }
}
