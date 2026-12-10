// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { withThemeByClassName } from "@storybook/addon-themes";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement, Fragment } from "react";
import { I18nProvider } from "react-aria-components";
import { themes } from "storybook/theming";

import { sampleCaptions } from "../src/features/editor/tools/captions/caption-text-fixtures";
import { sampleTranscriptWords } from "../src/features/editor/tools/transcript/transcript-panel-fixtures";
import { openPopupPanels } from "../src/features/popup-panel/api";
import { PopupPanelSync } from "../src/features/popup-panel/popup-panel-sync";
import { usePopupPanelStore } from "../src/features/popup-panel/store";
import {
  appDirection,
  applyDirection,
  appLocale,
  LANGUAGES,
  layoutLocale,
  loadAppLocale,
  loadLocale,
  PSEUDO,
  PSEUDO_BIDI,
} from "../src/i18n/i18n";
import { installInactiveWindowHoverBridge } from "../src/lib/inactive-window-hover";
import { installKeyboardNavigationModality } from "../src/lib/keyboard-navigation-modality";
import { isWindowsHost, stampPlatform } from "../src/lib/platform";
import { installSelectionGuard } from "../src/lib/selection-guard";
import { synchronizeSystemAccent } from "../src/lib/system-accent";
import { storyOnlineSearch } from "../src/storybook/story-online-search";
import { StandaloneListboxEntry } from "../src/windows/standalone-listbox-entry";

import { DocsPage } from "./docs-page";

import type { Decorator, Loader, Preview } from "@storybook/react-vite";

import "../src/index.css";
import "./styles.css";

const isNativePreview =
  new URLSearchParams(window.location.search).get("screenwide-native") === "1";

// The native preview has none of the app's windows, so Rust opens its menu
// window on this same page, marked: that page is the menu window, not the
// story (`storybook_native.rs`).
const isNativeMenuWindow =
  isNativePreview &&
  new URLSearchParams(window.location.search).get("screenwide-panel") === "1";

// The app stamps `data-platform` in `main.tsx` for what the OS dictates:
// shortcut labels and the traffic-light inset. The look is the same on both,
// so stories take the host's platform and offer no switch; a story about
// what differs, such as the Shortcuts pane's keyboard, pins one with
// `parameters.platform` (`withPlatform`).
const hostPlatform = isWindowsHost ? "windows" : "macos";

// The theme decorator applies its class only once the manager has sent the
// globals, so every reload rendered light first and then flipped. The iframe
// URL already carries the chosen theme in `globals`, so the class is applied
// here, before any story renders; the decorator takes over from there.
if (!isNativePreview) {
  const globals = new URLSearchParams(window.location.search).get("globals");
  const theme = /(?:^|;)theme:(\w+)/.exec(globals ?? "")?.[1] ?? "dark";
  document.documentElement.classList.add(theme === "light" ? "light" : "dark");
  stampPlatform(hostPlatform);
}

if (isNativePreview) {
  document.documentElement.classList.add("screenwide-native-preview");
  const systemDarkMode = window.matchMedia("(prefers-color-scheme: dark)");
  const synchronizeNativeTheme = ({
    matches,
  }: MediaQueryListEvent | MediaQueryList) => {
    document.documentElement.classList.toggle("dark", matches);
    document.documentElement.classList.toggle("light", !matches);
  };

  synchronizeNativeTheme(systemDarkMode);
  systemDarkMode.addEventListener("change", synchronizeNativeTheme);
  stampPlatform(hostPlatform);
  // The native preview runs inside the app shell, so the OS accent is real.
  synchronizeSystemAccent();
}

if (isNativeMenuWindow) {
  document.documentElement.classList.add("screenwide-native-menu");
  // The menu window never takes key status, so the pointer reaches it
  // through Rust, as it does the app's (`main.tsx`).
  installInactiveWindowHoverBridge();
} else if (isNativePreview) {
  // The panels' store outlives a launch in local storage. The app's island
  // clears it as the app starts (`popup-panel-sync.tsx`); the preview has no
  // island, so its story does, or a menu left open last time would make the
  // next right click on the same word close it rather than open it.
  void openPopupPanels().then((panels) => {
    usePopupPanelStore.getState().keepOnly(panels);
  });
}

/** A quarter second of silence as a WAV file, so a voice note decodes and
 * its play button runs without sound. */
const silentWav = () => {
  const samples = 2000;
  const view = new DataView(new ArrayBuffer(44 + samples * 2));
  const text = (offset: number, value: string) => {
    for (let index = 0; index < value.length; index += 1)
      view.setUint8(offset + index, value.charCodeAt(index));
  };
  text(0, "RIFF");
  view.setUint32(4, 36 + samples * 2, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, 8000, true); // sample rate
  view.setUint32(28, 16000, true); // byte rate
  view.setUint16(32, 2, true); // block align
  view.setUint16(34, 16, true); // bits per sample
  text(36, "data");
  view.setUint32(40, samples * 2, true);
  return view.buffer;
};

/** A picture for a story's library: a rounded block of `colour` at
 * `aspect`, as an SVG the page reads in place of a file. */
const storyPicture = (colour: string, aspect: number) => {
  const width = Math.round(120 * Math.min(aspect, 1.6));
  const height = Math.round(width / aspect);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${String(width)}" height="${String(height)}"><rect width="100%" height="100%" rx="12" fill="${colour}"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
};

/** Each word `find_transcript_marks` was asked about: its text, and
 * whether the edit has removed it. */
const askedWords = (payload: unknown): { removed: boolean; text: string }[] =>
  payload &&
  typeof payload === "object" &&
  "words" in payload &&
  Array.isArray(payload.words)
    ? payload.words.map((word: unknown) =>
        word && typeof word === "object"
          ? {
              removed: "removed" in word && word.removed === true,
              text:
                "text" in word && typeof word.text === "string"
                  ? word.text
                  : "",
            }
          : { removed: false, text: "" },
      )
    : [];

// A command refused as the app refuses it: the app rejects with the error
// its command returned, a string or an object, never an `Error`.
const refusedWith = (reason: unknown): Promise<never> =>
  // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- Tauri's invoke rejects with the command's own error value.
  Promise.reject(reason);

/** The fillers and profanity among the words asked about, by the sample
 * transcript's own few, found by their words alone as the lists would. Words
 * already removed are left out, as the app's own finding leaves them. */
const storyTranscriptMarks = (payload: unknown) => {
  const words = askedWords(payload);
  const found = (list: readonly string[]) =>
    words.flatMap(({ removed, text }, index) => {
      const folded = text.toLowerCase().replace(/[^\p{L}']/gu, "");
      return !removed && list.includes(folded)
        ? [{ first: index, folded, last: index }]
        : [];
    });
  return { fillers: found(["uh", "um"]), profanity: found(["damn"]) };
};

// Stub the Tauri runtime so stories mounting Tauri-touching components render
// outside the desktop app. This installs `window.__TAURI_INTERNALS__` with
// `invoke`, `transformCallback`, `unregisterCallback`, `runCallback`, and the
// event-plugin handler. Without it, e.g. `new Channel()` throws because
// `transformCallback` is undefined. Run as a module-load side effect so the
// runtime exists before the first story's effects fire. Data queries must keep
// their response shape, even without native content. Unknown commands resolve
// to `null`; these stories render layout rather than live pixels.
if (!isNativePreview) {
  mockIPC(
    (command, payload) => {
      switch (command) {
        // Caption previews are drawn by the native compositor, which a
        // browser story cannot reach; tiles show their names alone.
        case "get_recording_camera_picks":
        case "get_recording_keyboard_timeline":
        case "get_recording_moments":
        case "make_recording_captions":
        case "open_standalone_listboxes":
        case "render_caption_previews":
          return [];
        // A recording with nothing read from its cursor, keys or picture.
        case "get_recording_activity":
          return { clicks: [], picture: [], typing: [] };
        // A camera as recorded, with no effects made or being made.
        case "get_recording_camera_effects":
          return {
            canPickObjects: false,
            enhance: false,
            pending: [],
            pictures: [],
          };
        // A library of songs and sound effects, none carried by the story's
        // project, each with a made-up waveform.
        case "get_sound_library":
          return [
            ["Morning Light", 184_000],
            ["Long Theme", 236_000],
            [
              "Habanera from Carmen (Georges Bizet) - Golden Hour Strings",
              240_000,
            ],
            ["Whoosh", 1_200],
            ["Cartoon Cowbell", 1_300],
            ["Pop", 540],
          ].map(([title, durationMs], index) => ({
            addedMs: 0,
            durationMs,
            levels: Array.from(
              { length: 64 },
              (_, at) =>
                0.3 + 0.3 * Math.abs(Math.sin(at * (index + 2) * 0.37)),
            ),
            loudnessLufs: -18,
            name: `${String(index).repeat(32)}.mp3`,
            title,
          }));
        case "get_project_sounds":
          return [];
        case "get_sound_preview":
          return silentWav();
        // What Openverse finds, as the story asks (`answerOnlineSearch`):
        // by default three songs, sound effects or pictures, one of each
        // licence, so the badges and their credits show, songs with their
        // genres.
        case "search_openverse": {
          const isPicture =
            typeof payload === "object" &&
            "kind" in payload &&
            payload.kind === "image";
          const isMusic =
            typeof payload === "object" &&
            "kind" in payload &&
            payload.kind === "music";
          switch (storyOnlineSearch()) {
            case "searching":
              return new Promise(() => undefined);
            case "nothing":
              return { found: [], pageCount: 0 };
            case "busy":
            case "unavailable":
              return refusedWith(storyOnlineSearch());
            case "usedUp":
              return refusedWith({
                usedUp: { until: Date.UTC(2026, 10, 15) },
              });
            case "found":
            case "withdrawn":
              break;
          }
          const rows = isMusic
            ? ([
                ["Morning Walk", "Ana Reyes", "by", 184_000, "acoustic"],
                ["Soft Piano Theme", "keys", "cc0", 152_000, "classical"],
                ["Old Radio Swing", null, "pdm", 201_000, "jazz"],
              ] as const)
            : ([
                ["Rain on a tin roof", "Ana Reyes", "by", 48_000, null],
                ["Soft piano loop", "keys", "cc0", 92_000, null],
                ["Old radio", null, "pdm", 7_400, null],
              ] as const);
          const colours = ["#22d3ee", "#fb7185", "#a78bfa"];
          return {
            found: rows.map(
              ([title, creator, license, durationMs, genre], index) => ({
                attribution: `"${title}" is licensed under ${license}.`,
                creator,
                creatorUrl: null,
                durationMs: isPicture ? null : durationMs,
                filetype: isPicture ? "png" : "mp3",
                height: null,
                id: `found-${String(index)}`,
                landingUrl: null,
                license,
                licenseUrl: null,
                licenseVersion: null,
                tags: {
                  genres: genre ? [genre] : [],
                  moods: [],
                  tempo: null,
                  vocals: null,
                },
                thumbnail: isPicture ? storyPicture(colours[index], 1.4) : null,
                title,
                url: isPicture
                  ? storyPicture(colours[index], 1.4)
                  : "https://example.org",
                width: null,
              }),
            ),
            pageCount: 2,
          };
        }
        // A download that comes over two seconds, then leaves the results
        // for the library, or is refused as no longer offered.
        case "add_openverse_sound":
        case "add_openverse_picture": {
          const channel =
            typeof payload === "object" && "onProgress" in payload
              ? (payload.onProgress as { onmessage?: (n: number) => void })
              : null;
          const fetched =
            command === "add_openverse_sound" ? { name: "found.mp3" } : "found";
          const isWithdrawn = storyOnlineSearch() === "withdrawn";
          return new Promise((done) => {
            let step = 0;
            const timer = setInterval(() => {
              step += 1;
              channel?.onmessage?.(step / 10);
              if (step < 10) return;
              clearInterval(timer);
              done(isWithdrawn ? refusedWith("withdrawn") : fetched);
            }, 200);
          });
        }
        // A few pictures given to images, two from files, the rest pasted,
        // each drawn as a shape so the tiles can be told apart.
        case "get_picture_library":
          return [
            ["Logo", "#f97316", 1],
            [null, "#38bdf8", 16 / 9],
            ["Arrow sticker", "#a3e635", 1],
            [null, "#e879f9", 3 / 4],
            [null, "#facc15", 2],
          ].map(([title, colour, aspect], index) => ({
            addedMs: Date.UTC(2026, 10, 12 - index, 10),
            art: { aspect, asset: `image:${String(index).repeat(32)}` },
            file: storyPicture(String(colour), Number(aspect)),
            name: String(index).repeat(32),
            title,
          }));
        // No transcription model set up, as on a fresh install.
        case "get_transcription_state":
          return { language: "system", models: [], systemLanguage: "en" };
        case "installed_font_families": {
          const every = [100, 200, 300, 400, 500, 600, 700, 800, 900];
          // The app's own families, as the editor lists them, among a few
          // a system has.
          return [
            { italic: false, name: "Anton", weights: [400] },
            { italic: false, name: "DM Sans", weights: every },
            { italic: true, name: "Georgia", weights: [400, 700] },
            {
              italic: true,
              name: "Helvetica Neue",
              weights: [100, 300, 400, 500, 700],
            },
            { italic: true, name: "Instrument Serif", weights: [400] },
            { italic: false, name: "Montserrat", weights: every },
            { italic: true, name: "Times New Roman", weights: [400, 700] },
          ];
        }
        case "find_transcript_marks":
          return storyTranscriptMarks(payload);
        // The sample transcript and the captions made of it, for panels
        // that read them from the editor rather than their snapshot.
        case "get_recording_transcript":
          return {
            language: "en",
            model: "story",
            words: sampleTranscriptWords,
          };
        case "recording_captions":
          return sampleCaptions;
        case "get_recording_moment_note":
          return silentWav();
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  // `getCurrentWindow()` reads the label of the window this page runs in
  // off the runtime's metadata, which the IPC mock alone does not install.
  // The label is not an editor's, so `currentEditorKind()` stays null and
  // an editor story takes its workspace from the artifact it is given.
  mockWindows("storybook");
  // A story's files are already addresses the page can read (`storyPicture`).
  const internals: unknown = Reflect.get(window, "__TAURI_INTERNALS__");
  if (internals && typeof internals === "object")
    Reflect.set(internals, "convertFileSrc", (path: string) => path);
}

// Initialize React Aria's focus tracking before Storybook's test loader wraps
// HTMLElement.prototype.focus. Lazy initialization after that wrapper is unsafe.
const [reactAria, storybookComponents] = await Promise.all([
  import("react-aria"),
  import("storybook/internal/components"),
]);

Object.freeze([reactAria.useOverlay, storybookComponents.Button]);

const disposeKeyboardNavigation = installKeyboardNavigationModality();
// As the app's windows select (`main.tsx`).
const disposeSelectionGuard = installSelectionGuard();
const previewHot = (
  import.meta as { hot?: { dispose: (cb: () => void) => void } }
).hot;
previewHot?.dispose(() => {
  disposeKeyboardNavigation();
  disposeSelectionGuard();
});

// Storybook holds each render open until running animations finish, capped at
// 5 s, and runs decorator effects such as the theme class only afterwards.
// OverlayScrollbars moves its handles with scroll-driven animations, which run
// for as long as they exist and never finish, so every story with a
// `ScrollArea` stalled for the full cap. Only clock-driven animations can
// finish, so the preview reports only those.
const nativeGetAnimations = document.getAnimations.bind(document);
document.getAnimations = () =>
  nativeGetAnimations().filter(
    (animation) => animation.timeline instanceof DocumentTimeline,
  );
// Removing the own property restores the prototype's method.
previewHot?.dispose(() => Reflect.deleteProperty(document, "getAnimations"));

const languageNames = new Intl.DisplayNames(["en"], { type: "language" });

const preview: Preview = {
  globalTypes: isNativePreview
    ? {}
    : {
        // Lays any language out right to left, to check mirroring with text
        // that still reads.
        direction: {
          description: "Layout direction",
          toolbar: {
            dynamicTitle: true,
            icon: "transfer",
            items: [
              { title: "Language's direction", value: "auto" },
              { title: "Right to left", value: "rtl" },
            ],
            title: "Direction",
          },
        },
        // Every translation in `locales/`, and the pseudo-locales: one shows
        // text that skips translation and layouts that break under longer
        // words, the other the same in a right-to-left layout.
        locale: {
          description: "Language",
          toolbar: {
            dynamicTitle: true,
            icon: "globe",
            items: [
              ...LANGUAGES.map((language) => ({
                title: languageNames.of(language) ?? language,
                value: language,
              })),
              { title: "Pseudo-locale", value: PSEUDO },
              { title: "Pseudo-locale (right to left)", value: PSEUDO_BIDI },
            ],
            title: "Language",
          },
        },
        // The notch on MacBooks, which the recording controls are laid out
        // around when there is one. Switched by its own toolbar toggle
        // (`notch-tool.tsx`), shown only on stories that set
        // `parameters.notch`.
        notch: { description: "MacBook notch" },
      },
  initialGlobals: isNativePreview
    ? {}
    : { direction: "auto", locale: LANGUAGES[0], notch: "on" },
  parameters: {
    controls: {
      matchers: {
        color: /(background|color)$/i,
        date: /Date$/i,
      },
    },
    docs: {
      page: DocsPage,
      theme: themes.dark,
    },
    options: {
      // The layers bottom up, as the source builds on them; work in progress
      // after. Alphabetical within each group.
      storySort: {
        method: "alphabetical",
        order: [
          "Foundations",
          "Primitives",
          "Composites",
          "Features",
          "Legacy",
        ],
      },
    },
  },
  tags: ["autodocs"],
};

// Loaded before each render, so a story's first frame is in the language.
// The native preview runs in the app shell, so it takes the app's language.
const loadStoryLocale: Loader = async ({ globals }) => {
  if (isNativePreview) {
    await loadAppLocale();
    return {};
  }
  const language =
    typeof globals.locale === "string" ? globals.locale : LANGUAGES[0];
  await loadLocale({ formatLocale: language, language });
  applyDirection(storyDirection(globals));
  return {};
};

const storyDirection = (globals: Record<string, unknown>) =>
  globals.direction === "rtl" ? "rtl" : appDirection();

// Keyed by language and direction so a switch remounts the story and nothing
// keeps text or layout from the previous one.
const withLocale: Decorator = (Story, { globals }) => {
  const { language } = appLocale();
  const direction = storyDirection(globals);
  return createElement(
    I18nProvider,
    { key: `${language}-${direction}`, locale: layoutLocale(direction) },
    Story(),
  );
};

// Stamped while the story renders, before its parts read it, and on every
// story, so one pinned to Windows leaves nothing behind for the next.
// Keyed by platform, so a switch remounts the story.
const withPlatform: Decorator = (Story, { parameters }) => {
  const platform = parameters.platform === "windows" ? "windows" : hostPlatform;
  stampPlatform(platform);
  return createElement(Fragment, { key: platform }, Story());
};

export const loaders = [loadStoryLocale];

// A story opens menus in the menu window as its app window would, which
// keeps the shared panel store in step with it.
const withNativeMenus: Decorator = (Story) =>
  isNativeMenuWindow
    ? createElement(StandaloneListboxEntry)
    : createElement(Fragment, null, createElement(PopupPanelSync), Story());

export const decorators = (
  isNativePreview
    ? [withNativeMenus, withLocale]
    : [
        withLocale,
        withPlatform,
        withThemeByClassName({
          defaultTheme: "dark",
          parentSelector: "html",
          themes: {
            dark: "dark",
            light: "light",
          },
        }),
      ]
) as Decorator[];

export default preview;
