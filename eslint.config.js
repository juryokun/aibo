import js from '@eslint/js';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  { ignores: ['dist/', 'target/', 'mock/', 'src-tauri/'] },
  js.configs.recommended,
  // 画面の文言の全角空白は意図したもの
  { rules: { 'no-irregular-whitespace': ['error', { skipTemplates: true }] } },
  {
    files: ['**/*.ts'],
    extends: [tseslint.configs.recommendedTypeChecked],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
  },
);
