// 画面の表示と入力だけを担当する。計算と入力の解釈は Rust 側（src-tauri/src/api.rs）。
import { call, memoExists, type Command } from './api';
import { bulkScreen } from './bulk';
import { detailPanel } from './detail';
import type { BulkView } from './types';
import { button, esc, memoLook, pname } from './html';
import { planScreen } from './plan';
import { reportScreen } from './report';
import { settingsScreen, syncDayForm } from './settings';
import { state, type Tab } from './state';
import { tasksScreen } from './tasks';
import { todayScreen } from './today';
import type { SettingsView } from './types';
import type {
  Detail,
  GroupKey,
  PlanView,
  TasksView,
  TodayView,
  ReportView,
} from './types';

type Field = HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
type Screen =
  | { tab: 'bulk'; view: BulkView }
  | { tab: 'today'; view: TodayView }
  | { tab: 'tasks'; view: TasksView }
  | { tab: 'plan'; view: PlanView }
  | { tab: 'report'; view: ReportView }
  | { tab: 'settings'; view: SettingsView };

let screen: Screen | null = null;
let detail: Detail | null = null;
let message = '';
let version: number | null = null;
let loadedAt = 0;
let pointer = false; // 押している間は描き直さない（クリックが消えるため）
let pending = false;

const $ = (id: string) => document.getElementById(id);
/** index.html に必ずある要素 */
const el = (id: string) => $(id) as HTMLElement;
const isField = (x: unknown): x is Field =>
  x instanceof HTMLInputElement ||
  x instanceof HTMLSelectElement ||
  x instanceof HTMLTextAreaElement;

function renderSide() {
  const side = el('side');
  side.hidden = !detail;
  const top = el('top').offsetHeight;
  side.style.top = `${top}px`;
  side.style.height = `calc(100vh - ${top}px)`;
  side.innerHTML = detail ? detailPanel(detail) : '';
}

function renderBar() {
  const r = screen?.view.running;
  let html = r
    ? `<div class="row">● 計測中 <b>${esc(r.title)}</b> ${pname(r.project)} <span class="time" id="elapsed"></span>
    <label>開始 <input type="time" id="runFrom" value="${r.startTime}"></label>${button('stop', '■ 停止', '', 'primary')}
    ${button('discard', '破棄')}${r.forgotten ? '<span class="warn">⚠ 止め忘れていませんか？停止後に終了時刻を直せます</span>' : ''}</div>`
    : '';
  if (message) html += `<div class="bad">${esc(message)}</div>`;
  el('bar').innerHTML = html;
  tick();
}

function tick() {
  const target = $('elapsed');
  const r = screen?.view.running;
  if (!target || !r) return;
  const s = r.elapsed + Math.floor((Date.now() - loadedAt) / 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  target.textContent = `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

const FORMS = [
  'quick',
  'detailAdd',
  'dayAdd',
  'bulkProject',
  'bulkOp',
  'paste',
];
const formOf = (id: string) => $(id) as HTMLFormElement | null;

// 描き直すと消える、追加フォームの入力途中の値とフォーカスを控える
function keepInputs() {
  const forms = FORMS.flatMap((id) => {
    const form = formOf(id);
    if (
      !form ||
      (id === 'detailAdd' && form.dataset.task !== String(detail?.id)) ||
      // 操作を切り替えたら、前の入力値は引き継がない
      (id === 'bulkOp' && form.dataset.op !== state.bulk.op)
    )
      return [];
    return [{ id, values: [...new FormData(form)] }];
  });
  const active = document.activeElement;
  let focus: string | null = null;
  if (active instanceof HTMLElement && active.dataset.k)
    focus = `[data-k="${active.dataset.k}"]`;
  else if (
    isField(active) &&
    active.form &&
    FORMS.includes(active.form.id) &&
    active.name
  )
    focus = `#${active.form.id} [name="${active.name}"]`;
  // 日付や数値の欄はカーソル位置を持たない（null になる）
  const caret =
    active instanceof HTMLInputElement
      ? ([active.selectionStart, active.selectionEnd] as const)
      : null;
  return () => {
    for (const { id, values } of forms) {
      for (const [name, value] of values) {
        const field = formOf(id)?.elements.namedItem(name);
        if (isField(field) && typeof value === 'string') field.value = value;
      }
    }
    const target = focus ? document.querySelector<HTMLElement>(focus) : null;
    target?.focus();
    if (target instanceof HTMLInputElement && caret) {
      const [start, end] = caret;
      if (start !== null && end !== null) target.setSelectionRange(start, end);
    }
  };
}

const TABS: [Tab | null, string][] = [
  ['today', '今日'],
  ['tasks', 'タスク'],
  ['bulk', '一括編集'],
  ['plan', '見込み'],
  ['report', '工数'],
  ['settings', '設定'],
];

function screenHtml(s: Screen) {
  switch (s.tab) {
    case 'bulk':
      return bulkScreen(s.view);
    case 'today':
      return todayScreen(s.view);
    case 'tasks':
      return tasksScreen(s.view);
    case 'plan':
      return planScreen(s.view);
    case 'report':
      return reportScreen(s.view);
    case 'settings':
      return settingsScreen(s.view);
  }
}

function render() {
  if (pointer) {
    pending = true;
    return;
  }
  if (!screen) return;
  const restore = keepInputs();
  const scroll = el('side').scrollTop;
  const mark = screen.view.draftCount ? ' ●' : '';
  el('nav').innerHTML = TABS.map(([key, label]) =>
    key
      ? `<button class="${state.tab === key ? 'on' : ''}" data-act="tab" data-value="${key}">${label}${key === 'bulk' ? mark : ''}</button>`
      : `<button disabled title="準備中">${label}</button>`,
  ).join('');
  el('date').textContent = screen.view.todayLabel;
  el('page').innerHTML = screenHtml(screen);
  el('main').classList.toggle('full', screen.tab === 'bulk');
  renderBar();
  renderSide();
  const add = $('detailAdd');
  if (add && detail) add.dataset.task = String(detail.id);
  el('side').scrollTop = scroll;
  measure();
  restore();
  syncDayForm(false);
  void checkMemo();
}

// CSS の固定で使う寸法を入れる。固定そのものは CSS（sticky）が行う
function measure() {
  const main = el('main');
  main.style.setProperty('--main-w', `${main.clientWidth}px`);
  for (const block of main.querySelectorAll<HTMLElement>('.pin-block')) {
    block.parentElement?.style.setProperty(
      '--pin-h',
      `${block.offsetHeight}px`,
    );
  }
}

async function fetchScreen(tab: Tab): Promise<Screen> {
  switch (tab) {
    case 'bulk': {
      const { lateOnly, sort, keep } = state.bulk;
      return {
        tab,
        view: await call('bulk', { ...state.filter, lateOnly, sort, keep }),
      };
    }
    case 'today':
      return { tab, view: await call('today', { day: state.day }) };
    case 'tasks':
      return { tab, view: await call('tasks', state.filter) };
    case 'plan':
      return {
        tab,
        view: await call('plan', {
          weeks: state.planWeeks,
          projectId: state.filter.projectId,
        }),
      };
    case 'report':
      return {
        tab,
        view: await call('report', { month: state.month, cell: state.cell }),
      };
    case 'settings':
      return {
        tab,
        view: await call('settings', { from: state.exFrom, to: state.exTo }),
      };
  }
}

async function load() {
  const next = await fetchScreen(state.tab);
  if (next.tab !== state.tab) return; // 読み込み中に画面を切り替えた
  screen = next;
  if (next.tab === 'bulk') {
    const ids = next.view.rows.map((t) => t.id);
    state.bulk.keep = ids;
    state.bulk.picked = new Set(ids.filter((id) => state.bulk.picked.has(id)));
  }
  detail =
    state.detailId === null
      ? null
      : await call('detail', { id: state.detailId });
  if (!detail) state.detailId = null;
  loadedAt = Date.now();
  render();
}

// 外部コマンドを呼ぶので、画面の表示は待たせない。
// 描き直すと入力中の値が消えるので、ボタンの見た目だけを書き換える
let memoCheck = 0;
async function checkMemo() {
  const buttons = [...document.querySelectorAll<HTMLElement>('[data-memo]')];
  if (!buttons.length) return;
  const ids = [...new Set(buttons.map((b) => Number(b.dataset.memo)))];
  const check = ++memoCheck;
  const memo = await memoExists(ids).then(
    (found) => ({
      found: new Set(ids.filter((_, i) => found?.[i])),
      error: '',
    }),
    (e: unknown) => ({ found: new Set<number>(), error: String(e) }),
  );
  if (check !== memoCheck) return; // 後から始めた確認がある
  state.memo = memo;
  // 待つ間に描き直されることがあるので、ボタンを取り直す
  for (const button of document.querySelectorAll<HTMLElement>('[data-memo]')) {
    const { cls, title } = memoLook(Number(button.dataset.memo));
    button.classList.remove('has-memo', 'memo-unknown');
    if (cls) button.classList.add(cls);
    button.title = title;
  }
}

function openDetail(id: number) {
  if (state.detailId !== id) {
    state.detailId = id;
    state.confirmDelete = false;
    detail = null;
    el('side').scrollTop = 0;
  }
  return load();
}

function closeDetail() {
  // 入力中の欄を先に確定させる
  if (document.activeElement instanceof HTMLElement)
    document.activeElement.blur();
  state.detailId = null;
  detail = null;
  state.confirmDelete = false;
  render();
}

// 操作して読み直す。失敗したらメッセージを出し、入力欄は元の値に戻る。
async function act(operation: () => Promise<unknown>) {
  message = '';
  try {
    await operation();
  } catch (e) {
    message = String(e);
  }
  await load();
}

// 日次サマリの行（今日の画面は data-group、詳細パネルは data-day）
function totalTarget(
  source: HTMLElement,
): { day: string; key: GroupKey } | null {
  const { group, day, cell } = source.dataset;
  const selected = screen?.tab === 'report' ? screen.view.selected : null;
  if (cell !== undefined && selected)
    return { day: selected.date, key: selected.groups[Number(cell)].key };
  if (group !== undefined && screen?.tab === 'today') {
    return {
      day: screen.view.day,
      key: screen.view.summary[Number(group)].key,
    };
  }
  if (day !== undefined && detail)
    return { day: detail.days[Number(day)].date, key: { taskId: detail.id } };
  return null;
}

function setRange(kind: string | undefined) {
  const { filter } = state;
  if (kind === 'this') Object.assign(filter, { from: null, to: null });
  if (kind === 'all') Object.assign(filter, { from: '', to: '' });
  if (kind === 'last' && screen) {
    const [y, m] = screen.view.today.split('-').map(Number);
    const iso = (d: Date) =>
      `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    Object.assign(filter, {
      from: iso(new Date(y, m - 2, 1)),
      to: iso(new Date(y, m - 1, 0)),
    });
  }
}

/** 引数が id だけの操作 */
const ID_COMMANDS = [
  'start_task',
  'open_memo',
  'start_recurrence',
  'complete',
  'reopen',
  'hold',
  'release',
  'delete_task',
  'delete_entry',
  'delete_recurrence',
  'move_project_up',
  'archive_project',
  'restore_project',
] as const satisfies readonly Command[];

/** 絞り込みや並び替えを変えたら、行を並べ直す */
function reorder() {
  state.bulk.keep = null;
  state.bulk.picked.clear();
  state.bulk.note = '';
}

const editPicked = (field: string, value: string | boolean) =>
  [...state.bulk.picked].map((id) => ({ id, field, value }));

async function onBulkButton(name: string, source: HTMLElement) {
  const { bulk } = state;
  if (name === 'bulk_sort') {
    bulk.sort =
      bulk.sort === source.dataset.value ? '' : (source.dataset.value ?? '');
    bulk.keep = null;
    return load();
  }
  bulk.note = '';
  if (name === 'bulk_unpick') {
    bulk.picked.clear();
    return render();
  }
  if (name === 'bulk_apply' || name === 'bulk_discard') {
    await act(() => call(name, {}));
    reorder();
    return load();
  }
  if (name === 'bulk_done')
    return act(() =>
      call('bulk_edit', {
        edits: editPicked('done', state.filter.state === 'open'),
      }),
    );
  const field = name === 'bulk_delete' ? 'delete' : 'revert';
  return act(() => call('bulk_edit', { edits: editPicked(field, '') }));
}

/** 「まとめて変更」の反映 */
function runBulk(op: string, value: string) {
  const ids = [...state.bulk.picked];
  state.bulk.note = '';
  if (op === 'startNone')
    return act(() => call('bulk_edit', { edits: editPicked('startDate', '') }));
  if (op === 'dueNone')
    return act(() => call('bulk_edit', { edits: editPicked('due', '') }));
  if (value === '') {
    state.bulk.note = '値を入力してから「反映」を押してください';
    return render();
  }
  if (op === 'shift')
    return act(() => call('bulk_shift', { ids, days: value }));
  if (op === 'startDate' || op === 'startOn') {
    const type = op === 'startOn' ? 'on' : 'after';
    const edits = [
      ...editPicked('startDate', value),
      ...editPicked('startType', type),
    ];
    return act(() => call('bulk_edit', { edits }));
  }
  return act(() => call('bulk_edit', { edits: editPicked(op, value) }));
}

async function onButton(source: HTMLElement) {
  const name = source.dataset.act;
  const id = Number(source.dataset.id);
  switch (name) {
    case 'open':
      return openDetail(id);
    case 'close':
      return closeDetail();
    case 'month':
      state.month = source.dataset.value ?? '';
      state.cell = null;
      return load();
    case 'cell': {
      const projectId = Number(source.dataset.project);
      const date = source.dataset.date ?? '';
      const same =
        state.cell?.projectId === projectId && state.cell.date === date;
      state.cell = same ? null : { projectId, date };
      state.recordsOpen = false;
      return load();
    }
    case 'weeks':
      state.planWeeks = Number(source.dataset.value);
      return load();
    case 'ex_range':
      state.exFrom = source.dataset.value === 'all' ? '' : null;
      state.exTo = '';
      return load();
    case 'tab':
      state.confirmProject = null;
      state.tab = source.dataset.value as Tab;
      reorder();
      if (state.tab === 'bulk') {
        state.detailId = null;
        detail = null;
      }
      return load();
    case 'state':
      state.filter.state = source.dataset.value === 'done' ? 'done' : 'open';
      reorder();
      return load();
    case 'range':
      setRange(source.dataset.value);
      reorder();
      return load();
  }
  if (name?.startsWith('bulk_')) return onBulkButton(name, source);
  if (name === 'delete_task' && !state.confirmDelete) {
    state.confirmDelete = true;
    return render();
  }
  state.confirmDelete = false;
  if (name === 'delete_project') {
    if (state.confirmProject !== id) {
      state.confirmProject = id;
      return render();
    }
    state.confirmProject = null;
    return act(async () => {
      await call(name, { id });
      // 消したプロジェクトでの絞り込みは解く
      if (state.filter.projectId === id) state.filter.projectId = null;
      if (state.cell?.projectId === id) state.cell = null;
    });
  }
  state.confirmProject = null;
  if (
    name === 'stop' ||
    name === 'discard' ||
    name === 'add_recurrence' ||
    name === 'add_project'
  )
    return act(() => call(name, {}));
  if (name === 'delete_exception')
    return act(() => call(name, { date: source.dataset.date ?? '' }));
  if (name === 'rule_move' && screen?.tab === 'settings') {
    const rules = screen.view.rules.map(({ key, enabled }) => ({
      key,
      enabled,
    }));
    const from = Number(source.dataset.index);
    const to = from + Number(source.dataset.value);
    [rules[from], rules[to]] = [rules[to], rules[from]];
    return act(() => call('save_rules', { rules }));
  }
  if (name === 'reset_total') {
    const target = totalTarget(source);
    if (target) await act(() => call(name, target));
    return;
  }
  if (name === 'log_recurrence' && screen?.tab === 'today') {
    const { day } = screen.view;
    return act(() => call(name, { id, day }));
  }
  const command = ID_COMMANDS.find((c) => c === name);
  if (!command) return;
  await act(() => call(command, { id }));
  // 保留にしたら、理由と再開予定日を入れられるように開く
  if (command === 'hold') await openDetail(id);
}

function save(field: Field) {
  const id = Number(field.dataset.id);
  const { value } = field;
  switch (field.dataset.change) {
    case 'field': {
      const checked =
        field instanceof HTMLInputElement && field.type === 'checkbox'
          ? field.checked
          : value;
      return act(() =>
        call('update_task', {
          id,
          field: field.dataset.field ?? '',
          value: checked,
        }),
      );
    }
    case 'bcell': {
      const checked =
        field instanceof HTMLInputElement && field.type === 'checkbox'
          ? field.checked
          : value;
      const edit = { id, field: field.dataset.field ?? '', value: checked };
      return act(() => call('bulk_edit', { edits: [edit] }));
    }
    case 'bulkNew':
      if (!value.trim()) return;
      field.value = '';
      return act(() =>
        call('bulk_add', { title: value, projectId: state.filter.projectId }),
      );
    case 'bulkOp':
      state.bulk.op = value;
      return render();
    case 'pick':
      if (state.bulk.picked.has(id)) state.bulk.picked.delete(id);
      else state.bulk.picked.add(id);
      return render();
    case 'pickAll': {
      const all = field instanceof HTMLInputElement && field.checked;
      state.bulk.picked = new Set(all ? state.bulk.keep : []);
      return render();
    }
    case 'lateOnly':
      state.bulk.lateOnly = field instanceof HTMLInputElement && field.checked;
      reorder();
      return load();
    case 'project':
      reorder();
      state.filter.projectId = value ? Number(value) : null;
      return load();
    case 'range':
      reorder();
      state.filter[field.dataset.field === 'to' ? 'to' : 'from'] = value;
      return load();
    case 'work':
      return act(() => call('set_work', { value }));
    case 'urgent':
      return act(() => call('set_urgent', { value }));
    case 'rule': {
      if (screen?.tab !== 'settings' || !(field instanceof HTMLInputElement))
        return;
      const rules = screen.view.rules.map(({ key, enabled }) => ({
        key,
        enabled,
      }));
      rules[Number(field.dataset.index)].enabled = field.checked;
      return act(() => call('save_rules', { rules }));
    }
    case 'exType':
      return act(() =>
        call('set_exception_type', {
          date: field.dataset.date ?? '',
          type: value,
        }),
      );
    case 'exHours': {
      const kind = field.dataset.field === 'leave' ? 'leave' : 'hours';
      return act(() =>
        call('set_exception_hours', {
          date: field.dataset.date ?? '',
          kind,
          value,
        }),
      );
    }
    case 'exRange':
      if (field.dataset.field === 'to') state.exTo = value;
      else state.exFrom = value;
      return load();
    case 'recur':
      return act(() =>
        call('update_recurrence', {
          id,
          field: field.dataset.field ?? '',
          value,
        }),
      );
    case 'project_field':
      return act(() =>
        call('update_project', { id, field: field.dataset.field ?? '', value }),
      );
    case 'est':
      return act(() => call('update_task', { id, field: 'est', value }));
    case 'total': {
      const target = totalTarget(field);
      return target
        ? act(() => call('set_total', { ...target, value }))
        : undefined;
    }
    case 'minutes':
      return act(() => call('set_minutes', { id, value }));
    case 'times': {
      const inputs = field
        .closest('.rec, tr')
        ?.querySelectorAll<HTMLInputElement>('input[type=time]');
      if (!inputs) return;
      const [start, end] = inputs;
      return act(() =>
        call('set_times', { id, start: start.value, end: end.value }),
      );
    }
  }
}

// 日付と時刻は、打っている途中で値が変わるので、欄を離れた時か Enter で保存する
const typed = (x: unknown): x is HTMLInputElement =>
  x instanceof HTMLInputElement &&
  (x.type === 'date' || x.type === 'time') &&
  (x.dataset.change !== undefined || x.id === 'runFrom');

function commit(input: HTMLInputElement) {
  if (input.value === input.defaultValue) return;
  input.defaultValue = input.value;
  if (input.id === 'runFrom')
    return act(() => call('set_start', { time: input.value }));
  return save(input);
}

async function submit(form: HTMLFormElement) {
  const data = new FormData(form);
  const text = (name: string) => {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
  };
  message = '';
  if (form.id === 'bulkProject')
    return act(() =>
      call('bulk_edit', { edits: editPicked('projectId', text('value')) }),
    );
  if (form.id === 'bulkOp') return runBulk(text('op'), text('value'));
  try {
    if (form.id === 'paste') {
      state.bulk.note = await call('bulk_paste', {
        text: text('text'),
        projectId: state.filter.projectId,
      });
    } else if (form.id === 'quick') {
      await call('add_task', {
        title: text('title'),
        projectId: Number(text('projectId')),
        est: text('est'),
        due: text('due'),
        importance: Number(text('importance')),
      });
    } else if (form.id === 'dayAdd') {
      await call('add_exception', {
        from: text('from'),
        to: text('to'),
        type: text('type'),
        value: text('value'),
      });
    } else if (state.detailId !== null) {
      await call('add_entry', {
        id: state.detailId,
        date: text('date'),
        from: text('from'),
        to: text('to'),
        value: text('value'),
        memo: text('memo'),
      });
    }
    form.reset();
  } catch (e) {
    message = String(e);
  }
  await load();
}

document.addEventListener('click', (ev) => {
  if (!(ev.target instanceof Element)) return;
  const source = ev.target.closest<HTMLElement>('[data-act]');
  if (source) return void onButton(source);
  const row = ev.target.closest<HTMLElement>('tr[data-row]');
  if (row && !ev.target.closest('input,select,textarea,button,a,label'))
    void openDetail(Number(row.dataset.row));
});

document.addEventListener('focusout', (ev) => {
  if (typed(ev.target)) void commit(ev.target);
});

document.addEventListener('change', (ev) => {
  const field = ev.target;
  if (!isField(field)) return;
  if (field.id === 'day' && screen) {
    state.day = field.value === screen.view.today ? '' : field.value;
    return void load();
  }
  if (field.form?.id === 'dayAdd' && field.name === 'type')
    return syncDayForm(true);
  if (!typed(field) && field.dataset.change) void save(field);
});

window.addEventListener('resize', measure);
// Suzuri でメモを作って戻ってきたら、すぐに反映する
window.addEventListener('focus', () => void checkMemo());

// toggle は伝わらないので、キャプチャで受ける
document.addEventListener(
  'toggle',
  (ev) => {
    if (!(ev.target instanceof HTMLDetailsElement)) return;
    if (ev.target.id === 'records') state.recordsOpen = ev.target.open;
    if (ev.target.id === 'arch') state.archiveOpen = ev.target.open;
    if (ev.target.id === 'pasteBox') state.bulk.pasteOpen = ev.target.open;
  },
  true,
);

document.addEventListener('submit', (ev) => {
  ev.preventDefault();
  if (ev.target instanceof HTMLFormElement) void submit(ev.target);
});

// セレクトはメニューが開くと pointerup が届かないので、押下中にしない（選んでも描き直されなくなる）
document.addEventListener(
  'pointerdown',
  (ev) =>
    (pointer = !(ev.target instanceof Element && ev.target.closest('select'))),
  true,
);
for (const name of ['pointerup', 'pointercancel']) {
  document.addEventListener(
    name,
    () => {
      pointer = false;
      setTimeout(() => {
        if (pending) {
          pending = false;
          render();
        }
      });
    },
    true,
  );
}

// 一括編集の表は、Enter で下の行、Shift+Enter で上の行の同じ列へ移る（移ると入力が確定する）
function moveRow(field: Field, up: boolean) {
  const row = field.closest('tr');
  const next = up ? row?.previousElementSibling : row?.nextElementSibling;
  const target =
    next?.querySelector<HTMLElement>(`[data-field="${field.dataset.field}"]`) ??
    next?.querySelector<HTMLElement>('[data-change="bulkNew"]');
  if (target) target.focus();
  else field.blur();
}

document.addEventListener('keydown', (ev) => {
  if (
    ev.key === 'Enter' &&
    !ev.isComposing &&
    isField(ev.target) &&
    ev.target.dataset.change === 'bcell'
  ) {
    ev.preventDefault();
    moveRow(ev.target, ev.shiftKey);
  } else if (ev.key === 'Enter' && typed(ev.target)) void commit(ev.target);
  else if (ev.key === 'Escape' && !ev.isComposing && state.detailId !== null)
    closeDetail();
});

// 日本語変換の確定の Enter では登録しない（IME の確定は keyCode 229）
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter' && (ev.isComposing || ev.keyCode === 229))
    ev.preventDefault();
});

// aibo コマンドの書き込みと日付の変化を反映する。入力中は待つ。
async function watch() {
  try {
    const next = await call('version', {});
    const typing = document.activeElement?.matches(
      'input:not(#quick input), textarea, select',
    );
    const stale = next !== version || Date.now() - loadedAt > 60000;
    if (stale && !typing) {
      version = next;
      await load();
    }
  } catch (e) {
    message = String(e);
    renderBar();
  }
}

// 開発版は本番と見分けられるようにする
void call('dev', {}).then((dev) => {
  document.documentElement.classList.toggle('dev', dev);
  el('dev').hidden = !dev;
});
setInterval(tick, 1000);
setInterval(() => void watch(), 1000);
void watch();
