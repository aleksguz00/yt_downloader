//! План скачивания плейлиста отдельными файлами (PL-4, PL-5, PL-8): куда лягут файлы
//! и как будут называться. Имена считает ядро — те же функции, что и очередь при
//! скачивании, поэтому предпросмотр в интерфейсе совпадает с итоговыми файлами.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::naming::{NameTemplate, sanitize_file_name};
use crate::paths::resolve_output_dir;
use crate::settings::DownloadSettings;
use crate::ytdlp::format::FormatOptions;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanRequest {
    /// Общая папка; `None` — из настроек или системные «Загрузки».
    pub output_dir: Option<PathBuf>,
    /// Положить файлы в подпапку с названием плейлиста (PL-5).
    pub subfolder: bool,
    pub playlist: String,
    pub template: String,
    /// Цифр в номере (ведущие нули).
    pub width: u8,
    /// Формат — от него зависит расширение.
    pub options: FormatOptions,
    /// Выбранные видео в порядке скачивания.
    pub entries: Vec<PlanEntry>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanEntry {
    /// `{n}` — номер по порядку после сортировки.
    pub number: u32,
    pub title: String,
    pub channel: Option<String>,
    pub video_id: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistPlan {
    /// Куда лягут файлы (с подпапкой, если она выбрана).
    pub dir: PathBuf,
    /// Файлы в порядке `entries`.
    pub files: Vec<PlannedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlannedFile {
    /// Имя без расширения — его получает очередь (`DownloadRequest.file_name`).
    pub base: String,
    /// Имя с расширением — для показа.
    pub name: String,
    /// Такой файл уже есть: при скачивании он будет пропущен (PL-8).
    pub exists: bool,
}

impl PlanRequest {
    /// Папка для файлов плейлиста.
    pub fn dir(&self, settings: &DownloadSettings) -> PathBuf {
        let base = resolve_output_dir(self.output_dir.as_deref(), None, settings).path;
        if self.subfolder {
            base.join(sanitize_file_name(&self.playlist))
        } else {
            base
        }
    }

    /// Шаблон имени для одного видео — его же получает очередь в `DownloadRequest`.
    pub fn template_for(&self, entry: &PlanEntry) -> NameTemplate {
        NameTemplate {
            template: self.template.clone(),
            number: entry.number,
            width: self.width,
            playlist: self.playlist.clone(),
            channel: entry.channel.clone(),
            video_id: Some(entry.video_id.clone()),
            upload_date: None,
        }
    }
}

/// Папка и имена файлов. Одинаковые имена внутри плейлиста (шаблон `{title}` и два видео
/// с одним названием) разводятся: «Имя», «Имя (2)» — иначе второе видео считалось бы
/// уже скачанным. Сравнение без учёта регистра: в Windows «A» и «a» — один файл.
pub fn plan(request: &PlanRequest, settings: &DownloadSettings) -> PlaylistPlan {
    let dir = request.dir(settings);
    let ext = request.options.final_ext();
    let mut taken = HashSet::new();
    let files = request
        .entries
        .iter()
        .map(|e| {
            let first = request.template_for(e).file_name(&e.title);
            let base = std::iter::once(first.clone())
                .chain((2..).map(|n| format!("{first} ({n})")))
                .find(|b| taken.insert(b.to_lowercase()))
                .expect("infinite iterator");
            let name = format!("{base}.{ext}");
            let exists = dir.join(&name).is_file();
            PlannedFile { base, name, exists }
        })
        .collect();
    PlaylistPlan { dir, files }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AudioFormat, CodecPreference, Container, DownloadMode};

    #[test]
    fn plans_names_folder_and_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let settings = DownloadSettings {
            default_dir: Some(dir.path().into()),
            ..Default::default()
        };
        let entry = |number: u32, title: &str| PlanEntry {
            number,
            title: title.into(),
            channel: None,
            video_id: format!("id{number}"),
        };
        let mut request = PlanRequest {
            output_dir: None,
            subfolder: true,
            playlist: "Курс: Rust?".into(),
            template: "{n} - {title}".into(),
            width: 2,
            options: FormatOptions {
                mode: DownloadMode::AudioOnly,
                max_height: None,
                container: Container::Mp4,
                audio_format: AudioFormat::Mp3,
                codec: CodecPreference::Auto,
            },
            entries: vec![entry(1, "Вступление"), entry(2, "Что/где")],
        };
        let folder = dir.path().join("Курс- Rust");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("02 - Что-где.mp3"), b"").unwrap();

        let names =
            |p: &PlaylistPlan| -> Vec<String> { p.files.iter().map(|f| f.name.clone()).collect() };
        let p = plan(&request, &settings);
        assert_eq!(p.dir, folder);
        assert_eq!(names(&p), ["01 - Вступление.mp3", "02 - Что-где.mp3"]);
        assert_eq!(p.files[1].base, "02 - Что-где");
        let exists: Vec<bool> = p.files.iter().map(|f| f.exists).collect();
        assert_eq!(exists, [false, true]);

        request.subfolder = false;
        request.template = "{date} {id}".into();
        let p = plan(&request, &settings);
        assert_eq!(p.dir, dir.path());
        // Дата неизвестна до скачивания — в предпросмотре видна как {date}.
        assert_eq!(p.files[0].name, "{date} id1.mp3");

        // Одинаковые названия без номера в шаблоне — разные файлы.
        request.template = "{title}".into();
        request.entries = vec![entry(1, "Intro"), entry(2, "intro"), entry(3, "Intro")];
        assert_eq!(
            names(&plan(&request, &settings)),
            ["Intro.mp3", "intro (2).mp3", "Intro (3).mp3"]
        );
    }
}
