/**
 * Shows the colors of `cprint("${bright green}done${reset}")` in the editor:
 * the text after a tag, up to the next tag or the end of the string, gets
 * the color the terminal would give it. The server finds the spans
 * (`xmake-analyzer/colorSpans`); `xmake-analyzer.colorDecorations` picks
 * the style, or turns them off.
 */

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { RequestType } from "vscode-languageclient/node";

const SECTION = "xmake-analyzer";
const LANGUAGE = "xmake";

interface ColorSpan {
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  /** `red`, `brightRed`, ..., or `#rrggbb`. */
  foreground?: string;
  background?: string;
  bold: boolean;
  dim: boolean;
  underline: boolean;
}

const ColorSpansRequest = new RequestType<
  { textDocument: { uri: string } },
  ColorSpan[] | null,
  void
>("xmake-analyzer/colorSpans");

type Mode = "background" | "foreground" | "off";

/** The 16 colors of the default terminal theme of VS Code, for the backgrounds. */
const PALETTE: Record<string, string> = {
  black: "#000000",
  red: "#cd3131",
  green: "#0dbc79",
  yellow: "#e5e510",
  blue: "#2472c8",
  magenta: "#bc3fbc",
  cyan: "#11a8cd",
  white: "#e5e5e5",
  brightBlack: "#666666",
  brightRed: "#f14c4c",
  brightGreen: "#23d18b",
  brightYellow: "#f5f543",
  brightBlue: "#3b8eea",
  brightMagenta: "#d670d6",
  brightCyan: "#29b8db",
  brightWhite: "#e5e5e5",
};

/** A translucent background: the text stays readable. */
function backgroundOf(color: string): string {
  const hex = color.startsWith("#") ? color : (PALETTE[color] ?? "#808080");
  return `${hex}55`;
}

/** The text color: a named color follows the terminal colors of the theme. */
function foregroundOf(color: string): string | vscode.ThemeColor {
  if (color.startsWith("#")) return color;
  return new vscode.ThemeColor(`terminal.ansi${color[0].toUpperCase()}${color.slice(1)}`);
}

function renderOptions(span: ColorSpan, mode: Mode): vscode.DecorationRenderOptions {
  const options: vscode.DecorationRenderOptions = {};
  if (mode === "background") {
    const color = span.background ?? span.foreground;
    if (color) options.backgroundColor = backgroundOf(color);
  } else {
    if (span.foreground) options.color = foregroundOf(span.foreground);
    if (span.background) options.backgroundColor = backgroundOf(span.background);
  }
  if (span.bold) options.fontWeight = "bold";
  if (span.dim) options.opacity = "0.6";
  if (span.underline) options.textDecoration = "underline";
  return options;
}

export function registerColorDecorations(
  context: vscode.ExtensionContext,
  getClient: () => LanguageClient | undefined,
): { refresh(): void } {
  /** One decoration type per style, kept while the mode stays. */
  const types = new Map<string, vscode.TextEditorDecorationType>();
  const timers = new Map<string, NodeJS.Timeout>();

  const mode = (): Mode =>
    vscode.workspace.getConfiguration(SECTION).get<Mode>("colorDecorations") ?? "background";

  const clearTypes = (): void => {
    for (const type of types.values()) type.dispose();
    types.clear();
  };

  const decorate = async (editor: vscode.TextEditor): Promise<void> => {
    const client = getClient();
    const current = mode();
    if (editor.document.languageId !== LANGUAGE || !client?.isRunning()) return;
    const byStyle = new Map<string, vscode.Range[]>();
    if (current !== "off") {
      const version = editor.document.version;
      let spans: ColorSpan[] | null;
      try {
        spans = await client.sendRequest(ColorSpansRequest, {
          textDocument: { uri: editor.document.uri.toString() },
        });
      } catch {
        return;
      }
      // Edited meanwhile: the next request decorates it.
      if (editor.document.version !== version) return;
      for (const span of spans ?? []) {
        const options = renderOptions(span, current);
        const key = JSON.stringify(options);
        if (!types.has(key)) types.set(key, vscode.window.createTextEditorDecorationType(options));
        const range = new vscode.Range(
          span.range.start.line,
          span.range.start.character,
          span.range.end.line,
          span.range.end.character,
        );
        const ranges = byStyle.get(key) ?? [];
        ranges.push(range);
        byStyle.set(key, ranges);
      }
    }
    for (const [key, type] of types) editor.setDecorations(type, byStyle.get(key) ?? []);
  };

  const schedule = (editor: vscode.TextEditor, delay: number): void => {
    const key = editor.document.uri.toString();
    clearTimeout(timers.get(key));
    timers.set(
      key,
      setTimeout(() => {
        timers.delete(key);
        void decorate(editor);
      }, delay),
    );
  };

  const refresh = (): void => {
    for (const editor of vscode.window.visibleTextEditors) schedule(editor, 0);
  };

  context.subscriptions.push(
    vscode.window.onDidChangeVisibleTextEditors((editors) => {
      for (const editor of editors) schedule(editor, 0);
    }),
    vscode.workspace.onDidChangeTextDocument((e) => {
      for (const editor of vscode.window.visibleTextEditors) {
        if (editor.document === e.document) schedule(editor, 200);
      }
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration(`${SECTION}.colorDecorations`)) return;
      // The styles depend on the mode.
      clearTypes();
      refresh();
    }),
    { dispose: clearTypes },
  );
  return { refresh };
}
