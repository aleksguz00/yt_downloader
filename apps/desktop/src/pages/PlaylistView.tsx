import { open } from "@tauri-apps/plugin-dialog";
import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadMode,
  DownloadRequest,
  PlanRequest,
  PlaylistEntry,
} from "@ytd/shared";
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  Download,
  FileCheck,
  FileVideo,
  Film,
  FolderOpen,
  GripVertical,
  RotateCcw,
  X,
} from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
  memo,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { Segmented } from "../components/Segmented";
import { api, describeError } from "../lib/api";
import { formatDuration } from "../lib/format";
import { log } from "../lib/logger";
import {
  AUDIO_FORMAT_LABEL,
  AUDIO_FORMATS,
  CODECS,
  CONTAINERS,
  QUALITY_OPTIONS,
} from "../lib/options";
import {
  hasDirection,
  isDownloadable,
  moveItem,
  NAME_PRESETS,
  numberWidth,
  parseRange,
  PRESET_TEMPLATE,
  SORT_KEYS,
  type SortKey,
  TEMPLATE_VARS,
  totalDuration,
} from "../lib/playlist";
import { useErrorText } from "../lib/useErrorText";
import { useBatch } from "../state/batch-context";
import { useJobs } from "../state/jobs-context";
import { type OpenPlaylist, type PlaylistSettings, usePlaylist } from "../state/playlist-context";
import { useSettings } from "../state/settings-context";
import styles from "./PlaylistView.module.css";

/** Ключи коротких подписей «почему не скачать» (полные тексты — downloadErrors.*). */
const PROBLEM_KEY = {
  unavailable: "unavailable",
  live: "live",
  loginRequired: "loginRequired",
  ageRestricted: "loginRequired",
  playlist: "playlist",
} as const;

/** Свой у каждого нажатия «Скачать»: один плейлист можно поставить в очередь дважды. */
function newGroupId(playlistId: string): string {
  return `${playlistId}:${Date.now()}`;
}

function templateOf(s: PlaylistSettings): string {
  return s.preset === "custom" ? s.custom : PRESET_TEMPLATE[s.preset];
}

/** Плейлист (этап 5, PL-1…PL-8): выбор, порядок, имена, «Скачать». */
export function PlaylistView({ playlist }: { playlist: OpenPlaylist }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const pl = usePlaylist();
  const batch = useBatch();
  const jobs = useJobs();
  const errorText = useErrorText();
  const { settings: appSettings, appInfo } = useSettings();
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const { info, byIndex, order, selected, settings } = playlist;
  const { options } = settings;
  const merge = settings.output === "merge";
  const audioOnly = options.mode === "audioOnly";
  const defaultDir = appSettings.downloads.defaultDir ?? appInfo.systemDownloadsDir;
  const baseDir = settings.dir ?? defaultDir;
  const template = templateOf(settings);

  const available = info.entries.filter(isDownloadable);
  // Отмеченные в порядке скачивания: их номер {n} — позиция здесь (PL-4).
  const targets = order
    .map((i) => byIndex.get(i))
    .filter((e): e is PlaylistEntry => e !== undefined && selected.has(e.index));
  const numberOf = new Map(targets.map((e, i) => [e.index, i + 1]));
  const width = numberWidth(targets.length, settings.pad);
  const duration = totalDuration(targets);

  const planRequest = (): PlanRequest => ({
    outputDir: settings.dir,
    subfolder: settings.subfolder,
    playlist: info.title,
    template,
    width,
    options,
    entries: targets.map((e, i) => ({
      number: i + 1,
      title: e.title,
      channel: e.channel,
      videoId: e.id,
    })),
  });

  // Итоговые имена считает ядро (как при скачивании) — с небольшой задержкой после изменений.
  const nameOf = usePlannedNames(
    merge ? null : planRequest(),
    targets.map((e) => e.index),
  );
  const existing = targets.filter((e) => nameOf.get(e.index)?.exists).length;

  const chooseDir = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("pages.links.chooseDirTitle"),
      defaultPath: baseDir,
    });
    if (typeof picked === "string") pl.update({ dir: picked });
  };

  const download = async () => {
    setError(null);
    setAdding(true);
    try {
      if (merge) {
        await jobs.add({
          url: info.url,
          title: info.title,
          thumbnail: info.thumbnail,
          duration: duration.unknown === 0 ? duration.seconds : null,
          options,
          outputDir: settings.dir,
          fileName: settings.mergedName.trim() || null,
          merge: targets.map((e) => ({ url: e.url, title: e.title })),
        });
      } else {
        // Папку и имена берём из свежего плана — те же, что показаны в предпросмотре
        // (одинаковые названия там уже разведены: «Имя», «Имя (2)»).
        const { dir, files } = await api.playlistPlan(planRequest());
        // Дату публикации заранее не узнать — такое имя очередь соберёт по шаблону сама.
        const byTemplate = template.includes("{date}");
        const group = { id: newGroupId(info.id), title: info.title };
        const requests: DownloadRequest[] = targets.map((e, i) => ({
          url: e.url,
          title: e.title,
          thumbnail: e.thumbnail,
          duration: e.duration,
          options,
          outputDir: dir,
          fileName: byTemplate ? null : (files[i]?.base ?? null),
          nameTemplate: byTemplate
            ? {
                template,
                number: i + 1,
                width,
                playlist: info.title,
                channel: e.channel,
                videoId: e.id,
                uploadDate: null,
              }
            : null,
          // Уже скачанное не качается заново (PL-8).
          onFileExists: "skip",
          group,
        }));
        await jobs.addMany(requests);
      }
      if (playlist.source.kind === "batch") batch.remove([playlist.source.itemId]);
      pl.close();
      void navigate("/queue");
    } catch (e) {
      setAdding(false);
      setError(errorText(e));
    }
  };

  const summary = [
    t(`format.mode.${options.mode}`),
    audioOnly
      ? AUDIO_FORMAT_LABEL[options.audioFormat]
      : [
          options.maxHeight === null
            ? t("settings.qualityBest")
            : t("pages.links.batch.upTo", { height: options.maxHeight }),
          options.container.toUpperCase(),
        ].join(" · "),
    merge ? t("pages.playlist.outputMerge") : t(`pages.playlist.presetShort.${settings.preset}`),
  ].join(" · ");

  const meta = [
    info.channel,
    t("pages.playlist.videos", { count: info.entries.length }),
    duration.seconds > 0 && targets.length === info.entries.length
      ? formatDuration(duration.seconds)
      : null,
  ].filter(Boolean);

  return (
    <div className={styles.playlist}>
      <header className={styles.head}>
        <div className={styles.headThumb}>
          {info.thumbnail ? <img src={info.thumbnail} alt="" /> : <Film size={28} />}
        </div>
        <div className={styles.headText}>
          <h2 title={info.title}>{info.title}</h2>
          <p>{meta.join(" · ")}</p>
        </div>
        <button
          type="button"
          data-variant="icon"
          title={t("pages.playlist.close")}
          aria-label={t("pages.playlist.close")}
          onClick={pl.close}
        >
          <X size={20} />
        </button>
      </header>

      <details className={styles.card}>
        <summary className={styles.summary}>
          <span className={styles.summaryTitle}>{t("pages.playlist.settings")}</span>
          <span className={styles.summaryText}>{summary}</span>
        </summary>

        <Row label={t("pages.links.mode")}>
          <Segmented<DownloadMode>
            value={options.mode}
            options={[
              ["videoAudio", t("format.mode.videoAudio")],
              ["audioOnly", t("format.mode.audioOnly")],
              ["videoOnly", t("format.mode.videoOnly")],
            ]}
            onChange={(mode) => pl.setOptions({ mode })}
          />
        </Row>

        {!audioOnly && (
          <Row label={t("pages.links.quality")} hint={t("settings.qualityHint")}>
            <select
              value={options.maxHeight ?? "best"}
              onChange={(e) =>
                pl.setOptions({
                  maxHeight: e.target.value === "best" ? null : Number(e.target.value),
                })
              }
            >
              {QUALITY_OPTIONS.map((h) => (
                <option key={h ?? "best"} value={h ?? "best"}>
                  {h === null
                    ? t("settings.qualityBest")
                    : t("pages.links.batch.upTo", { height: h })}
                </option>
              ))}
            </select>
          </Row>
        )}

        <Row label={t("pages.links.format")}>
          {audioOnly ? (
            <select
              value={options.audioFormat}
              onChange={(e) => pl.setOptions({ audioFormat: e.target.value as AudioFormat })}
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {AUDIO_FORMAT_LABEL[f]}
                </option>
              ))}
            </select>
          ) : (
            <select
              value={options.container}
              onChange={(e) => pl.setOptions({ container: e.target.value as Container })}
            >
              {CONTAINERS.map((c) => (
                <option key={c} value={c}>
                  {c.toUpperCase()}
                </option>
              ))}
            </select>
          )}
        </Row>

        {!audioOnly && (
          <Row label={t("pages.links.codec")} hint={t(`format.codecHint.${options.codec}`)}>
            <select
              value={options.codec}
              onChange={(e) => pl.setOptions({ codec: e.target.value as CodecPreference })}
            >
              {CODECS.map((c) => (
                <option
                  key={c}
                  value={c}
                  disabled={c === "compatibility" && options.container === "webm"}
                >
                  {t(`format.codec.${c}`)}
                </option>
              ))}
            </select>
          </Row>
        )}

        <Row
          label={t("pages.playlist.output")}
          hint={merge ? t("pages.playlist.mergeHint") : undefined}
        >
          <Segmented<PlaylistSettings["output"]>
            value={settings.output}
            options={[
              ["files", t("pages.playlist.outputFiles")],
              ["merge", t("pages.playlist.outputMerge")],
            ]}
            onChange={(output) => pl.update({ output })}
          />
        </Row>

        <Row label={t("pages.links.folder")}>
          <div className={styles.inline}>
            <code className={styles.path} title={baseDir}>
              {baseDir}
            </code>
            <button type="button" onClick={() => void chooseDir()}>
              <FolderOpen size={16} /> {t("pages.links.changeDir")}
            </button>
            {settings.dir !== null && (
              <button type="button" onClick={() => pl.update({ dir: null })}>
                <RotateCcw size={16} /> {t("pages.links.resetDir")}
              </button>
            )}
          </div>
          {!merge && (
            <label className={styles.check}>
              <input
                type="checkbox"
                checked={settings.subfolder}
                onChange={(e) => pl.update({ subfolder: e.target.checked })}
              />
              <span>{t("pages.playlist.subfolder")}</span>
            </label>
          )}
        </Row>

        {merge ? (
          <Row label={t("pages.links.fileName")}>
            <div className={styles.inline}>
              <input
                type="text"
                className={styles.grow}
                value={settings.mergedName}
                placeholder={info.title}
                onChange={(e) => pl.update({ mergedName: e.target.value })}
                spellCheck={false}
              />
              <span className={styles.muted}>
                .{audioOnly ? options.audioFormat : options.container}
              </span>
            </div>
          </Row>
        ) : (
          <Row
            label={t("pages.playlist.names")}
            hint={t("pages.playlist.vars", { vars: TEMPLATE_VARS.join(" ") })}
          >
            <div className={styles.stack}>
              <select
                value={settings.preset}
                onChange={(e) =>
                  pl.update({ preset: e.target.value as PlaylistSettings["preset"] })
                }
              >
                {NAME_PRESETS.map((p) => (
                  <option key={p} value={p}>
                    {t(`pages.playlist.preset.${p}`)}
                  </option>
                ))}
              </select>
              {settings.preset === "custom" && (
                <input
                  type="text"
                  value={settings.custom}
                  placeholder="{n} - {title}"
                  onChange={(e) => pl.update({ custom: e.target.value })}
                  spellCheck={false}
                />
              )}
              <label className={styles.check}>
                <input
                  type="checkbox"
                  checked={settings.pad}
                  onChange={(e) => pl.update({ pad: e.target.checked })}
                />
                <span>{t("pages.playlist.pad")}</span>
              </label>
              {template.includes("{date}") && (
                <small className={styles.muted}>{t("pages.playlist.dateHint")}</small>
              )}
            </div>
          </Row>
        )}
      </details>

      <Toolbar playlist={playlist} available={available.length} />

      {info.entries.length === 0 ? (
        <p className={styles.muted}>{t("pages.playlist.empty")}</p>
      ) : (
        <EntryList playlist={playlist} numberOf={numberOf} nameOf={nameOf} />
      )}

      <div className={styles.footer}>
        <div className={styles.footerInfo}>
          {error ? (
            <span className={styles.formError}>{error}</span>
          ) : targets.length === 0 ? (
            <span className={styles.muted}>{t("pages.playlist.nothingSelected")}</span>
          ) : (
            <span className={styles.muted}>
              {[
                duration.seconds > 0
                  ? t(
                      duration.unknown > 0
                        ? "pages.playlist.durationPartial"
                        : "pages.playlist.duration",
                      { time: formatDuration(duration.seconds) },
                    )
                  : null,
                existing > 0 ? t("pages.playlist.existingCount", { count: existing }) : null,
              ]
                .filter(Boolean)
                .join(" · ")}
            </span>
          )}
        </div>
        <button type="button" onClick={pl.close} disabled={adding}>
          {t("pages.playlist.close")}
        </button>
        <button
          type="button"
          data-variant="primary"
          disabled={adding || targets.length === 0}
          onClick={() => void download()}
        >
          <Download size={16} />
          {t(merge ? "pages.playlist.downloadMerged" : "pages.playlist.download", {
            count: targets.length,
          })}
        </button>
      </div>
    </div>
  );
}

type PlannedNames = Map<number, { name: string; exists: boolean }>;

/**
 * Имена файлов от ядра по `index` видео; `null` в запросе — не нужны (склейка).
 * Пока считается новый план, видны прежние имена — у тех же видео, а не по позиции.
 */
function usePlannedNames(request: PlanRequest | null, indices: number[]): PlannedNames {
  const [names, setNames] = useState<PlannedNames>(new Map());
  const key = request === null ? null : JSON.stringify({ request, indices });
  useEffect(() => {
    if (key === null) return;
    let stale = false;
    const timer = setTimeout(() => {
      const { request, indices } = JSON.parse(key) as { request: PlanRequest; indices: number[] };
      api
        .playlistPlan(request)
        .then((plan) => {
          if (stale) return;
          const next: PlannedNames = new Map();
          indices.forEach((index, i) => {
            const file = plan.files[i];
            if (file) next.set(index, { name: file.name, exists: file.exists });
          });
          setNames(next);
        })
        .catch((e: unknown) => log("warn", `playlist plan failed: ${describeError(e)}`));
    }, 150);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [key]);
  return useMemo(() => (key === null ? new Map() : names), [key, names]);
}

/** Выбор (все / диапазон) и сортировка. */
function Toolbar({ playlist, available }: { playlist: OpenPlaylist; available: number }) {
  const { t } = useTranslation();
  const pl = usePlaylist();
  const [range, setRange] = useState("");
  const [rangeError, setRangeError] = useState(false);
  const allRef = useRef<HTMLInputElement>(null);
  const { info, selected, sort, desc } = playlist;
  const count = selected.size;
  const unavailable = info.entries.length - available;

  useEffect(() => {
    if (allRef.current) allRef.current.indeterminate = count > 0 && count < available;
  }, [count, available]);

  const selectAll = (on: boolean) =>
    pl.setSelected(new Set(on ? info.entries.filter(isDownloadable).map((e) => e.index) : []));

  const applyRange = (e: FormEvent) => {
    e.preventDefault();
    const numbers = parseRange(range, info.entries.length);
    setRangeError(numbers === null);
    if (numbers === null) return;
    pl.setSelected(
      new Set(
        info.entries.filter((x) => isDownloadable(x) && numbers.has(x.index)).map((x) => x.index),
      ),
    );
  };

  const keys: SortKey[] = sort === "manual" ? [...SORT_KEYS, "manual"] : SORT_KEYS;

  return (
    <div className={styles.toolbar}>
      <label className={styles.selectAll}>
        <input
          ref={allRef}
          type="checkbox"
          checked={available > 0 && count === available}
          disabled={available === 0}
          onChange={(e) => selectAll(e.target.checked)}
          aria-label={t("pages.playlist.selectAll")}
        />
        <span>
          {t("pages.playlist.selected", { count, total: available })}
          {unavailable > 0 && (
            <span className={styles.muted}>
              {" · "}
              {t("pages.playlist.unavailableCount", { count: unavailable })}
            </span>
          )}
        </span>
      </label>

      <form className={styles.range} onSubmit={applyRange}>
        <input
          type="text"
          value={range}
          placeholder={t("pages.playlist.range")}
          aria-invalid={rangeError || undefined}
          title={rangeError ? t("pages.playlist.rangeError") : t("pages.playlist.rangeHint")}
          onChange={(e) => {
            setRange(e.target.value);
            setRangeError(false);
          }}
          spellCheck={false}
        />
        <button type="submit" disabled={!range.trim()}>
          {t("pages.playlist.rangeApply")}
        </button>
      </form>

      <div className={styles.sort}>
        <select
          value={sort}
          title={t("pages.playlist.sort")}
          aria-label={t("pages.playlist.sort")}
          onChange={(e) => {
            const key = e.target.value as SortKey;
            if (key !== "manual") pl.sortBy(key, false);
          }}
        >
          {keys.map((k) => (
            <option key={k} value={k}>
              {t(`pages.playlist.sorts.${k}`)}
            </option>
          ))}
        </select>
        {hasDirection(sort) && (
          <button
            type="button"
            data-variant="icon"
            title={desc ? t("pages.playlist.desc") : t("pages.playlist.asc")}
            aria-label={desc ? t("pages.playlist.desc") : t("pages.playlist.asc")}
            onClick={() => pl.sortBy(sort, !desc)}
          >
            {desc ? <ArrowDownWideNarrow size={18} /> : <ArrowUpNarrowWide size={18} />}
          </button>
        )}
      </div>
      {rangeError && <p className={styles.rangeError}>{t("pages.playlist.rangeError")}</p>}
    </div>
  );
}

/**
 * Список видео: отметки (с Shift — диапазоном), перетаскивание за ручку (PL-3).
 * Перетаскивание — на pointer-событиях, а не HTML5 drag & drop: тот в Tauri на Windows
 * перехватывается окном (приём файлов), а мышь, тачпад и перо так работают одинаково.
 */
function EntryList({
  playlist,
  numberOf,
  nameOf,
}: {
  playlist: OpenPlaylist;
  numberOf: Map<number, number>;
  nameOf: PlannedNames;
}) {
  const pl = usePlaylist();
  const { order, byIndex, selected } = playlist;
  const listRef = useRef<HTMLUListElement>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  // Позиция последнего щелчка по отметке — для Shift+щелчок.
  const lastClick = useRef<number | null>(null);

  // Обработчики видят свежее состояние через ref, а строкам передаются одни и те же
  // функции: иначе memo не помогал бы и каждое движение мыши перерисовывало бы весь список.
  const latest = useRef({ order, byIndex, selected, dragging, pl });
  useLayoutEffect(() => {
    latest.current = { order, byIndex, selected, dragging, pl };
  });

  const handlers = useMemo<RowHandlers>(() => {
    const toggle = (index: number, shift: boolean) => {
      const { order, byIndex, selected, pl } = latest.current;
      const pos = order.indexOf(index);
      const anchor = shift ? lastClick.current : null;
      const from = anchor === null ? pos : Math.min(anchor, pos);
      const to = anchor === null ? pos : Math.max(anchor, pos);
      const on = !selected.has(index);
      const next = new Set(selected);
      for (const i of order.slice(from, to + 1)) {
        const entry = byIndex.get(i);
        if (!entry || !isDownloadable(entry)) continue;
        if (on) next.add(i);
        else next.delete(i);
      }
      lastClick.current = pos;
      pl.setSelected(next);
    };
    const move = (e: PointerEvent<HTMLButtonElement>, index: number) => {
      const { order, dragging, pl } = latest.current;
      if (dragging !== index || !listRef.current) return;
      // Новое место — сколько других строк выше указателя (по их серединам).
      let to = 0;
      for (const row of Array.from(listRef.current.children) as HTMLElement[]) {
        if (Number(row.dataset.index) === index) continue;
        const box = row.getBoundingClientRect();
        if (e.clientY > box.top + box.height / 2) to++;
      }
      const next = moveItem(order, index, to);
      if (next.some((v, i) => v !== order[i])) pl.setOrder(next);
      autoScroll(listRef.current, e.clientY);
    };
    const key = (e: KeyboardEvent<HTMLButtonElement>, index: number) => {
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      const { order, pl } = latest.current;
      const to = order.indexOf(index) + (e.key === "ArrowUp" ? -1 : 1);
      if (to >= 0 && to < order.length) pl.setOrder(moveItem(order, index, to));
    };
    return {
      toggle,
      down: (e, index) => {
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        latest.current.dragging = index;
        setDragging(index);
      },
      move,
      up: () => {
        latest.current.dragging = null;
        setDragging(null);
      },
      key,
    };
  }, []);

  return (
    <ul className={styles.list} ref={listRef} data-dragging={dragging !== null || undefined}>
      {order.map((index) => {
        const entry = byIndex.get(index);
        if (!entry) return null;
        const planned = nameOf.get(index);
        return (
          <EntryRow
            key={index}
            entry={entry}
            checked={selected.has(index)}
            number={numberOf.get(index) ?? null}
            fileName={planned?.name ?? null}
            exists={planned?.exists ?? false}
            dragging={dragging === index}
            playlistChannel={playlist.info.channel}
            handlers={handlers}
          />
        );
      })}
    </ul>
  );
}

interface RowHandlers {
  toggle: (index: number, shift: boolean) => void;
  down: (e: PointerEvent<HTMLButtonElement>, index: number) => void;
  move: (e: PointerEvent<HTMLButtonElement>, index: number) => void;
  up: () => void;
  key: (e: KeyboardEvent<HTMLButtonElement>, index: number) => void;
}

/** Указатель у края области прокрутки при перетаскивании — прокручиваем. */
function autoScroll(list: HTMLElement, y: number) {
  const scroller = list.closest("main");
  if (!scroller) return;
  const box = scroller.getBoundingClientRect();
  // Внизу — запас на прилипшую панель с кнопками.
  if (y < box.top + 48) scroller.scrollBy(0, -16);
  else if (y > box.bottom - 96) scroller.scrollBy(0, 16);
}

/** Строка видео. memo: при отметке или перетаскивании перерисовываются только изменённые. */
const EntryRow = memo(function EntryRow({
  entry,
  checked,
  number,
  fileName,
  exists,
  dragging,
  playlistChannel,
  handlers,
}: {
  entry: PlaylistEntry;
  checked: boolean;
  number: number | null;
  fileName: string | null;
  exists: boolean;
  dragging: boolean;
  playlistChannel: string | null;
  handlers: RowHandlers;
}) {
  const { t } = useTranslation();
  const problem = entry.problem;
  // Номер в плейлисте — только если он не совпадает с номером файла (после сортировки),
  // канал — только если он не тот же, что у плейлиста: иначе в каждой строке одно и то же.
  const meta: string[] = [];
  if (number !== entry.index) meta.push(`#${entry.index}`);
  if (entry.channel && entry.channel !== playlistChannel) meta.push(entry.channel);

  return (
    <li
      className={styles.entry}
      data-index={entry.index}
      data-off={!checked || undefined}
      data-problem={problem !== null || undefined}
      data-dragging={dragging || undefined}
    >
      <input
        type="checkbox"
        className={styles.entryCheck}
        checked={checked}
        disabled={problem !== null}
        readOnly
        onClick={(e: MouseEvent<HTMLInputElement>) => handlers.toggle(entry.index, e.shiftKey)}
        aria-label={entry.title}
      />
      <div className={styles.thumb}>
        {entry.thumbnail ? (
          <img src={entry.thumbnail} alt="" loading="lazy" draggable={false} />
        ) : (
          <Film size={20} />
        )}
        {entry.duration !== null && (
          <span className={styles.duration}>{formatDuration(entry.duration)}</span>
        )}
      </div>
      <div className={styles.body}>
        <div className={styles.title} title={entry.title}>
          {number !== null && <span className={styles.number}>{number}</span>}
          {entry.title}
        </div>
        {(meta.length > 0 || problem !== null) && (
          <div className={styles.meta}>
            {meta.length > 0 && <span>{meta.join(" · ")}</span>}
            {problem !== null && (
              <span className={styles.problem} title={t(`downloadErrors.${problem}`)}>
                {t(
                  `pages.playlist.problem.${problem in PROBLEM_KEY ? PROBLEM_KEY[problem as keyof typeof PROBLEM_KEY] : "unavailable"}`,
                )}
              </span>
            )}
          </div>
        )}
        {checked && fileName !== null && (
          <div className={styles.file} title={fileName}>
            {exists ? <FileCheck size={14} /> : <FileVideo size={14} />}
            <span className={styles.fileName}>{fileName}</span>
            {exists && (
              <span className={styles.exists} title={t("pages.playlist.existsHint")}>
                {t("pages.playlist.exists")}
              </span>
            )}
          </div>
        )}
      </div>
      <button
        type="button"
        data-variant="icon"
        className={styles.handle}
        title={t("pages.playlist.drag")}
        aria-label={t("pages.playlist.drag")}
        onPointerDown={(e) => handlers.down(e, entry.index)}
        onPointerMove={(e) => handlers.move(e, entry.index)}
        onPointerUp={handlers.up}
        onPointerCancel={handlers.up}
        onKeyDown={(e) => handlers.key(e, entry.index)}
      >
        <GripVertical size={18} />
      </button>
    </li>
  );
});

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className={styles.row}>
      <div className={styles.label}>
        <span>{label}</span>
        {hint && <small>{hint}</small>}
      </div>
      <div className={styles.control}>{children}</div>
    </div>
  );
}
