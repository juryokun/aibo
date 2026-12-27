// 画面側だけで持つ状態
import type { Cell, TaskFilter } from './types';

export type Tab = 'today' | 'tasks' | 'plan' | 'report' | 'settings' | 'bulk';

export const state = {
  tab: 'today' as Tab,
  /** 実績欄で選んでいる日（空は今日） */
  day: '',
  filter: {
    state: 'open',
    projectId: null,
    from: null,
    to: null,
  } as TaskFilter,
  /** 詳細パネルで開いているタスク */
  detailId: null as number | null,
  confirmDelete: false,
  /** 工数画面の月（空は今月）と、内訳を出しているセル */
  month: '',
  cell: null as Cell | null,
  recordsOpen: false,
  /** 例外日の表示期間。from は null で先月1日から */
  exFrom: null as string | null,
  exTo: '',
  archiveOpen: false,
  bulk: {
    lateOnly: false,
    sort: '',
    /** 前回表示した行の並び。null で並べ直す */
    keep: null as number[] | null,
    picked: new Set<number>(),
    op: 'startDate',
    note: '',
    pasteOpen: false,
  },
};
