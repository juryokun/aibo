// 設定の画面
import { button, durBox, esc, pname } from './html';
import { state } from './state';
import type { SettingsView } from './types';

const DAY_TYPES = [
  ['off', '休暇'],
  ['half', '半休'],
  ['hourly', '時間休'],
  ['work', '休出'],
];
const CYCLES = [
  ['daily', '毎営業日'],
  ['weekly', '毎週'],
  ['monthly', '毎月'],
];
const WEEKDAYS = ['月', '火', '水', '木', '金'];

const options = (list: (string | number)[][], current: string | number) =>
  list
    .map(
      ([value, label]) =>
        `<option value="${value}" ${value === current ? 'selected' : ''}>${esc(label)}</option>`,
    )
    .join('');

function rulesCard(v: SettingsView) {
  const rows = v.rules
    .map(
      (r, i) => `<tr><td><span class="rank">${i + 1}</span></td>
     <td><label><input type="checkbox" data-change="rule" data-index="${i}" data-k="rule-${r.key}" ${r.enabled ? 'checked' : ''}> ${r.label}</label></td>
     <td>${button('rule_move', '↑', `data-index="${i}" data-value="-1" aria-label="上へ" ${i ? '' : 'disabled'}`)}
     ${button('rule_move', '↓', `data-index="${i}" data-value="1" aria-label="下へ" ${i < v.rules.length - 1 ? '' : 'disabled'}`)}</td></tr>`,
    )
    .join('');
  return `<div class="card"><h2>優先順位ルール（上から順に判定）</h2><table>${rows}</table></div>`;
}

function workCard(v: SettingsView) {
  return `<div class="card"><h2>稼働条件</h2><div class="row">
   <label>勤務時間 ${durBox(v.work, 'data-change="work" data-k="work"')}/日</label>
   <label>「期限が近い」= <input type="number" min="0" value="${v.urgentDays}" data-change="urgent" data-k="urgent">営業日以内</label>
  </div><p class="sub">土日は休みです。それ以外の日は、下の例外で登録します。</p></div>`;
}

function exceptionCard(v: SettingsView) {
  const rows = v.exceptions
    .map((x) => {
      const attr = (kind: string) =>
        `data-change="exHours" data-date="${x.date}" data-field="${kind}" data-k="${kind}${x.date}"`;
      return `<tr><td>${x.label}</td>
     <td><select data-change="exType" data-date="${x.date}" data-k="type${x.date}" aria-label="区分">${options(DAY_TYPES, x.type)}</select></td>
     <td>${x.leave === null ? '<span class="sub">—</span>' : durBox(x.leave, `${attr('leave')} aria-label="休む時間"`)}</td>
     <td>${x.type === 'work' || x.type === 'half' ? durBox(x.hours, `${attr('hours')} aria-label="勤務時間"`) : x.hours}</td>
     <td>${button('delete_exception', '削除', `data-date="${x.date}"`)}</td></tr>`;
    })
    .join('');
  const range = (name: 'from' | 'to', label: string) =>
    `<input type="date" value="${v[name]}" data-change="exRange" data-field="${name}" data-k="ex-${name}" aria-label="${label}">`;
  return `<div class="card"><h2>休日・勤務の例外</h2>
   <form id="dayAdd" class="row"><label>日付 <input type="date" name="from" required></label>
    <label>（〜 終了日 <input type="date" name="to">）</label>
    <select name="type" data-work="${esc(v.work)}" aria-label="区分">${options(DAY_TYPES, 'off')}</select>
    <label>時間 ${durBox('', 'name="value" disabled')}</label><button class="btn primary">登録</button></form>
   <p class="sub">同じ日を登録し直すと上書きします。「時間」は、時間休なら休む時間、休出なら働く時間です。期間で登録する場合、休出以外は土日を飛ばします。</p>
   <div class="row filters"><span class="sub">表示期間</span>${range('from', '表示期間の開始')} 〜 ${range('to', '表示期間の終了')}
    <button class="link" data-act="ex_range" data-value="recent">先月以降</button><button class="link" data-act="ex_range" data-value="all">すべて</button>
    <span class="sub">${v.exceptions.length}件 / 全${v.exceptionTotal}件</span></div>
   <table><tr><th>日付</th><th>区分</th><th>休む時間</th><th>勤務時間</th><th></th></tr>
   ${rows || '<tr><td colspan="5" class="sub">この期間の登録はありません</td></tr>'}</table></div>`;
}

function recurrenceCard(v: SettingsView) {
  const projects = v.projects.map((p) => [p.id, p.name]);
  const rows = v.recurrences
    .map((r) => {
      const attr = (field: string) =>
        `data-change="recur" data-id="${r.id}" data-field="${field}" data-k="${field}-r${r.id}"`;
      let arg = '—';
      if (r.cycle === 'weekly')
        arg = WEEKDAYS.map(
          (w, i) =>
            `<label><input type="checkbox" value="${i + 1}" data-change="recur" data-id="${r.id}" data-field="weekday" data-k="weekday${i + 1}-r${r.id}" ${r.weekdays.includes(i + 1) ? 'checked' : ''}>${w}</label>`,
        ).join(' ');
      if (r.cycle === 'monthly')
        arg = `<input type="number" min="1" max="31" value="${r.arg}" ${attr('arg')} aria-label="日">日`;
      return `<tr><td><input value="${esc(r.name)}" ${attr('name')} aria-label="名称"></td>
     <td><select ${attr('projectId')} aria-label="プロジェクト">${options(projects, r.projectId)}</select></td>
     <td>${durBox(r.minutes, `${attr('minutes')} aria-label="時間"`)}</td>
     <td><select ${attr('cycle')} aria-label="繰り返し">${options(CYCLES, r.cycle)}</select></td>
     <td>${arg}</td><td>${button('delete_recurrence', '削除', `data-id="${r.id}"`)}</td></tr>`;
    })
    .join('');
  return `<div class="card"><h2>繰り返しタスク（定例）</h2><table><tr><th>名称</th><th>プロジェクト</th><th>時間</th><th>繰り返し</th><th>曜日・日</th><th></th></tr>${rows}</table>
   ${button('add_recurrence', '＋ 定例を追加')} <span class="sub">休日にあたる回はスキップします。</span></div>`;
}

const deleteProject = (id: number) =>
  button(
    'delete_project',
    state.confirmProject === id ? '本当に削除する' : '削除',
    `data-id="${id}"`,
    'bad',
  );

function projectCard(v: SettingsView) {
  const rows = v.active
    .map((p, i) => {
      const input = (
        field: 'color' | 'name' | 'code',
        type: string,
        label: string,
      ) =>
        `<input type="${type}" value="${esc(p[field])}" data-change="project_field" data-id="${p.id}" data-field="${field}" data-k="${field}-p${p.id}" aria-label="${label}">`;
      return `<tr><td>${input('color', 'color', '色')}</td><td>${input('name', 'text', '名称')}</td><td>${input('code', 'text', '勤怠コード')}</td>
     <td>${button('move_project_up', '↑', `data-id="${p.id}" aria-label="上へ" ${i ? '' : 'disabled'}`)} ${button('archive_project', 'アーカイブ', `data-id="${p.id}"`)} ${deleteProject(p.id)}</td></tr>`;
    })
    .join('');
  const archived = v.archived
    .map(
      (
        p,
      ) => `<tr><td>${pname(p)}</td><td class="sub">${esc(p.code)}</td><td class="sub">累計実績 ${p.actual}</td>
     <td>${button('restore_project', '元に戻す', `data-id="${p.id}"`)} ${deleteProject(p.id)}</td></tr>`,
    )
    .join('');
  return `<div class="card"><h2>プロジェクト（上ほど優先）</h2><table><tr><th>色</th><th>名称</th><th>勤怠コード</th><th></th></tr>${rows}</table>
   ${button('add_project', '＋ プロジェクト追加')}
   ${archived ? `<details style="margin-top:12px" id="arch" ${state.archiveOpen ? 'open' : ''}><summary>アーカイブ済み ${v.archived.length}件</summary><table>${archived}</table></details>` : ''}</div>`;
}

export const settingsScreen = (v: SettingsView) =>
  projectCard(v) +
  recurrenceCard(v) +
  exceptionCard(v) +
  workCard(v) +
  rulesCard(v);

/** 追加フォームの「時間」欄は、時間休と休出だけ使う。reset で区分に合わせた既定値を入れる。 */
export function syncDayForm(reset: boolean) {
  const form = document.getElementById('dayAdd') as HTMLFormElement | null;
  if (!form) return;
  const type = form.elements.namedItem('type') as HTMLSelectElement;
  const time = form.elements.namedItem('value') as HTMLInputElement;
  time.disabled = !(type.value === 'hourly' || type.value === 'work');
  if (reset)
    time.value =
      type.value === 'hourly'
        ? '1h'
        : type.value === 'work'
          ? (type.dataset.work ?? '')
          : '';
}
