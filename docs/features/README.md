# 機能仕様書

実装とテストは、この配下の仕様書を正とする。`mock/index.html` は見た目の参考で、実装時に読む必要はない。

| ファイル | 内容 | テストID |
|---|---|---|
| [00-common.md](00-common.md) | 構成、データ、時間の書式、共通テストデータ | FMT |
| [01-tasks.md](01-tasks.md) | タスクの登録・編集・保留・完了・削除、一覧、詳細 | TSK |
| [02-scheduling.md](02-scheduling.md) | 優先順位、終了見込み、見込み画面 | SCH |
| [03-time.md](03-time.md) | タイマー、実績、日次サマリ、今日の画面 | TIM |
| [04-recurring.md](04-recurring.md) | 定例とバッファ | REC |
| [05-calendar.md](05-calendar.md) | 勤務日と例外日、稼働条件 | CAL |
| [06-projects.md](06-projects.md) | プロジェクト、アーカイブ | PRJ |
| [07-bulk-edit.md](07-bulk-edit.md) | 一括編集 | BLK |
| [08-report.md](08-report.md) | 工数レポート | RPT |
| [09-cli.md](09-cli.md) | `aibo` コマンドと Raycast | CLI |

## 実装の順番
1. `aibo-core`: データ、時間の書式（FMT）、暦と定例（CAL, REC）、優先順位と割り当て（SCH）
2. `aibo-core`: タスク、実績、プロジェクト（TSK, TIM, PRJ, RPT）
3. `aibo` コマンドと Raycast（CLI）— ここで突発タスクの登録を使い始められる
4. アプリの画面: 今日 → 詳細 → タスク → 見込み → 工数 → 設定
5. 一括編集（BLK）

## コーディング規約
[../coding.md](../coding.md)

## 実装状況
- 順番1・2（`crates/aibo-core`）: 実装済み。`cargo test` で FMT, CAL, REC, SCH, TSK, TIM, PRJ, RPT を確認
- 未実装: 一括編集の下書き（順番5）。そのためアーカイブの判定は、まだ下書きを見ない
- 順番3（`crates/aibo-cli`, `raycast/`）: 実装済み。CLI テストで確認（Raycast 上の動作は未確認）
- 順番4（`src-tauri/`, `src/`）: 今日の画面、タスク詳細パネル、タスク一覧、見込み画面、工数画面、設定画面、一括編集を実装済み
- 起動: 初回は `pnpm install`、その後は `pnpm start`（画面をビルドしてアプリを起動する）
- 順番4の残りと5は未着手

## 点検結果（2026-12-27、自己点検）
- 開発環境（Rust、Node、pnpm、Xcode、Raycast）はそろっている
- データ定義、操作の一覧、テストの前提（F0、時刻の固定）を定義した
- FMT, SCH, TIM-01〜10, TSK, REC, CAL, PRJ, BLK, RPT の期待値は、モックで同じ条件を作って確認した。TIM-11〜13 と CLI はモックでは未確認（実装のテストで確認）
- モックは時間を小数の時間で持つが、実装は分の整数。分未満の端数の出方は変わりうる
- 画面の細かな配置と配色は、仕様書ではなくモックを参考にする
- 着手前に【仮】の内容と [spec.md](../spec.md) の未決定を確認する

## 凡例
- 【仮】はモックで決めておらず、仕様書作成時に補った内容。変更してよい。
- テストIDはテストコードの名前に含める（例: `sch_03_skips_weekend`）。
