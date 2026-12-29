# 共通

## 構成
- macOS のデスクトップアプリ（Tauri）とコマンド `aibo`
- 【仮】業務ロジックは Rust の共通ライブラリ `aibo-core` に置き、アプリとコマンドの両方が使う
- 画面は TypeScript + Vite（フレームワークなし、`src/`、出力は `dist/`）。画面は計算を持たず、Tauri のコマンド `call` 経由で `src-tauri/src/api.rs` を呼ぶ
- 【仮】データは SQLite（WAL、busy_timeout 5秒）。本番（リリースビルド）は `~/Library/Application Support/aibo/aibo.db`、開発版（デバッグビルド。`pnpm start`、`cargo run`）は `~/Library/Application Support/aibo-dev/aibo.db`。環境変数 `AIBO_DB` があればそちらを使う
- 【仮】現在日時は `aibo-core` に引数で渡す（テストで固定するため）
- 外観は Gruvbox Dark 固定
- 【仮】開発版（デバッグビルド）は本番と見分けられるようにする。ウィンドウ名を「aibo（開発版）」にし、画面の上端にオレンジの線と「開発版」の札を出す。`pnpm start` では Dock のアイコンも、本番のアイコンに「DEV」を重ねたもの（`src-tauri/icons/dev.*`）にする
- 画面の上部（固定表示）: メニュー「今日・タスク・一括編集・見込み・工数・設定」と今日の日付、計測中のバー、エラーメッセージ。「サンプルに戻す」はモック専用で実装しない

## 開発環境
Rust 1.99、Node 22、pnpm 10、Xcode（確認済み）。構成【仮】:

```
crates/aibo-core/   ロジックと SQLite
crates/aibo-cli/    aibo コマンド
src-tauri/          アプリ（aibo-core を呼ぶだけ）
src/                画面（TypeScript）
raycast/            Script Command
```

## aibo-core の操作【仮】
どの操作も現在日時（`now`）を受け取る。変更系は1トランザクションで行い、失敗は理由つきのエラーを返す。

| 分類 | 操作 |
|---|---|
| タスク | add_task, update_task, complete_task, reopen_task, hold_task, release_task, delete_task |
| 計画 | ordered_tasks, schedule（タスクごとの日別の分、見込み日、状態）, today_list |
| 実績 | start_timer, stop_timer, discard_timer, set_timer_start, add_manual_entry, update_entry, delete_entry, set_day_total, reset_day_total, day_summary, month_report |
| 定例 | save_recurrence, delete_recurrence, recurrences_on, log_recurrence, recurrence_actual |
| 暦 | work_minutes(date), set_exceptions(from, to, type, minutes), set_exception_type, set_exception_minutes, delete_exception |
| プロジェクト | save_project, move_project_up, archive_project, restore_project, delete_project |
| 一括編集 | get_draft, save_draft, preview_draft, apply_draft, discard_draft |
| 設定 | get_settings, save_settings, save_rules |

下書きはテーブル `draft(id INTEGER PRIMARY KEY CHECK(id=1), json TEXT NOT NULL)` に保存する。

## 入力の制約【仮】
- 名称（タスク、プロジェクト、定例）は前後の空白を除いて1文字以上。空なら元の値に戻す
- urgent_days は0以上の整数。毎月の日は1〜31
- 色は `#rrggbb`

## テストの方針
| 対象 | 方法 |
|---|---|
| ロジック（FMT, SCH, TIM, TSK, REC, CAL, PRJ, BLK, RPT） | `cargo test`。メモリ上の SQLite に F0 を作り、`now` を指定 |
| コマンド（CLI） | 実行ファイルを起動。環境変数 `AIBO_DB`（一時ファイル）と `AIBO_NOW`（例: `2026-12-23T09:00`） |
| 画面の表示と操作 | 各仕様の画面の節を手動で確認 |

## データ
時間は**分の整数**で持つ。日付は `YYYY-MM-DD`、時刻は `HH:MM`（ローカル時刻）。

```sql
CREATE TABLE projects(id INTEGER PRIMARY KEY, name TEXT NOT NULL, code TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL, position INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 1,
  archived_date TEXT);                             -- アーカイブした日。使用中なら NULL
CREATE TABLE tasks(id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL REFERENCES projects,
  title TEXT NOT NULL, est_min INTEGER NOT NULL, remain_min INTEGER NOT NULL,
  importance INTEGER NOT NULL DEFAULT 2,          -- 3高 2中 1低
  due TEXT, start_date TEXT, start_type TEXT NOT NULL DEFAULT 'after',  -- after | on
  pinned INTEGER NOT NULL DEFAULT 0, done_date TEXT,                    -- NULL なら未完了
  held INTEGER NOT NULL DEFAULT 0, hold_reason TEXT NOT NULL DEFAULT '', resume_date TEXT,
  memo TEXT NOT NULL DEFAULT '', ticket TEXT NOT NULL DEFAULT '');
CREATE TABLE entries(id INTEGER PRIMARY KEY, date TEXT NOT NULL, project_id INTEGER NOT NULL REFERENCES projects,
  task_id INTEGER REFERENCES tasks, recur_id INTEGER,   -- recur は削除後も値を残す
  minutes INTEGER NOT NULL, start_time TEXT, end_time TEXT,
  memo TEXT NOT NULL DEFAULT '', is_adjust INTEGER NOT NULL DEFAULT 0);  -- 手修正の行は minutes が負になりうる
CREATE TABLE recurrences(id INTEGER PRIMARY KEY, name TEXT NOT NULL, project_id INTEGER NOT NULL REFERENCES projects,
  minutes INTEGER NOT NULL, cycle TEXT NOT NULL, arg INTEGER NOT NULL DEFAULT 1);  -- daily | weekdays(曜日のビット和。月=1,火=2,水=4,木=8,金=16) | monthly(1..31)。weekly(1=月..5=金)は以前の版の形で、読むだけ
CREATE TABLE day_exceptions(date TEXT PRIMARY KEY, type TEXT NOT NULL, work_min INTEGER NOT NULL);  -- off | half | hourly | work
CREATE TABLE rules(key TEXT PRIMARY KEY, position INTEGER NOT NULL, enabled INTEGER NOT NULL);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);  -- work_min, urgent_days, buffer_project_id
CREATE TABLE timer(id INTEGER PRIMARY KEY CHECK(id=1), project_id INTEGER NOT NULL, task_id INTEGER,
  recur_id INTEGER, memo TEXT NOT NULL DEFAULT '', started_at TEXT NOT NULL);  -- ISO 8601
```

### 初期データ【仮】
- プロジェクト: 「バッファ」1件（`buffer_project_id` に設定）
- 定例: 「割込み対応」バッファ、30分、毎営業日
- ルール（順に）: pin, urgent, imp, due, proj が有効。wip, small は無効
- 設定: work_min=450, urgent_days=3

## 時間の書式
- 表示: `1h30m`、`2h`、`45m`、0分は `0h`
- 入力: NFKC で全角を半角にし、小文字化、空白除去、`時間`→`h`、`分`→`m` の後に解釈する
- 単位のない整数は、**1桁なら時間、2桁以上なら分**（どの欄も同じ）。単位のない小数は時間
- `1h30` のように `h` の後の `m` がなければ補う
- 1分未満は四捨五入する
- 読めない入力は反映せず、元の値に戻して「工数は 1h30m、45m、1:30 の形で入力してください」を表示する
- タスクの予定工数だけは空欄を受け付ける（未入力。表示も空欄）

| ID | 入力 | 分 |
|---|---|---|
| FMT-01 | `1h30m` / `1h30` / `1.5h` / `1:30` | 90 |
| FMT-02 | `45m` | 45 |
| FMT-03 | `2` / `90` | 120 / 90 |
| FMT-04 | `１時間30分`（全角数字） | 90 |
| FMT-05 | `abc` / `1:75` / 空文字 | エラー |
| FMT-06 | 表示: 150分 / 60分 / 45分 / 0分 | `2h30m` / `1h` / `45m` / `0h` |

## 共通テストデータ F0
各テストは F0 から始め、書かれた差分だけを加える。

- 今日: 2026-12-23（水）。12/26・27 は土日。例外日なし
- 勤務 7h30m、urgent_days 3、定例なし、実績なし、タイマーなし
- プロジェクト: A（position 1）、B（position 2）。どちらも使用中
- ルール: pin, urgent, imp, due, proj の順で有効
- タスクは各テストで指定する。指定のない項目は A、重要度中、期限なし、日付なし、未完了
