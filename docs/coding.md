# コーディング規約

## Rust
- 書式は rustfmt の標準設定に従う（設定ファイルは置かない）
- 静的チェックは Clippy の標準設定。警告は残さない
- 命名は Rust の標準の慣習（型は `UpperCamelCase`、関数と変数は `snake_case`、定数は `SCREAMING_SNAKE_CASE`）

## TypeScript / CSS（`src/`）
- 型チェックは `tsc`（`strict`）、静的チェックは ESLint（`@eslint/js` と `typescript-eslint` の型情報を使う推奨ルール）、書式は Prettier（シングルクォート以外は標準）
- ビルドは Vite。画面のライブラリ（フレームワーク）は使わない
- Rust とやり取りするデータの型は `src/types.ts`、操作名と引数は `src/api.ts` に書く。`api.rs` を変えたら合わせて直す
- `any` を使わない
- 利用者が入力した文字列を HTML に入れるときは、必ず `esc()` を通す
- 計算と入力の解釈は画面に書かず、`src-tauri/src/api.rs` か `aibo-core` に置く
- クリックは `data-act` を付けて、1か所でまとめて受ける

## コミット前の確認
`cargo` の確認はアプリを含むため、先に画面をビルドする（`dist/` がないとコンパイルできない）。

```bash
pnpm install
pnpm check
pnpm build
cargo fmt --all --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

## 共通
- コメントと画面の文言は日本語
- 受け入れテストの関数名は、仕様書のテストIDを先頭に付ける（例: `sch_03_skips_weekend`）
- `mock/` は画面の検討用で、この規約の対象外
