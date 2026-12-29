// Rust（src-tauri/src/api.rs）とやり取りするデータの形。api.rs を変えたらここも直す。

export interface Project {
  name: string;
  color: string;
}

export interface Option {
  id: number;
  name: string;
}

export interface Status {
  text: string;
  tone: string;
}

export interface Running {
  title: string;
  project: Project;
  startTime: string;
  elapsed: number;
  forgotten: boolean;
}

/** どの画面にもあるもの */
export interface Frame {
  today: string;
  todayLabel: string;
  projects: Option[];
  running: Running | null;
  /** 一括編集の下書きの件数 */
  draftCount: number;
}

export type GroupKey =
  | { taskId: number; projectId?: undefined }
  | { taskId?: undefined; projectId: number; memo: string };

export interface EntryTimes {
  id: number;
  start: string | null;
  end: string | null;
  nextDay: boolean;
}

export interface TodayTask {
  id: number;
  rank: number | null;
  title: string;
  project: Project;
  projectId: number;
  due: string | null;
  startNote: string | null;
  planned: string;
  est: string;
  /** 実績の合計 */
  actual: string;
  running: boolean;
  done: boolean;
  held: boolean;
}

export interface Recurrence {
  id: number;
  name: string;
  project: Project;
  planned: string;
  actual: string | null;
  running: boolean;
}

export interface Summary {
  key: GroupKey;
  title: string;
  project: Project;
  records: EntryTimes[];
  total: string;
  adjust: string | null;
}

export interface TodayView extends Frame {
  day: string;
  dayLabel: string;
  isToday: boolean;
  needStart: string[];
  late: string[];
  list: TodayTask[];
  recurrences: Recurrence[];
  summary: Summary[];
  total: string;
  work: string;
  missing: string | null;
}

export interface OpenRow {
  id: number;
  rank: number;
  title: string;
  pinned: boolean;
  project: Project;
  importance: string;
  start: string | null;
  due: string | null;
  end: string | null;
  status: Status[];
  est: string;
  actual: string;
}

export interface HeldRow {
  id: number;
  title: string;
  reason: string;
  resume: string | null;
  due: string | null;
  end: string | null;
  status: Status[] | null;
}

export interface DoneRow {
  id: number;
  title: string;
  project: Project;
  doneDate: string;
  due: string | null;
  overdue: boolean;
  est: string;
  actual: string;
}

interface TaskFilterView extends Frame {
  projectId: number | null;
  from: string;
  to: string;
  options: Option[];
}

export interface OpenTasksView extends TaskFilterView {
  state: 'open';
  rows: OpenRow[];
  held: HeldRow[];
}

export interface DoneTasksView extends TaskFilterView {
  state: 'done';
  rows: DoneRow[];
  estTotal: string;
  actualTotal: string;
}

export type TasksView = OpenTasksView | DoneTasksView;

export interface PlanDay {
  month: number | null;
  day: number;
  week: string;
  off: boolean;
  mark: string | null;
  title: string;
}

export interface PlanRow {
  id: number;
  rank: number | null;
  held: boolean;
  title: string;
  project: Project;
  end: string | null;
  status: Status[];
  cells: { time: string | null; due: boolean; on: boolean }[];
}

export interface PlanView extends Frame {
  weeks: number;
  projectId: number | null;
  options: Option[];
  days: PlanDay[];
  rows: PlanRow[];
  work: string;
}

export interface BreakdownGroup extends Summary {
  ticket: string;
  count: number;
  recorded: string;
}

export interface Breakdown {
  date: string;
  label: string;
  project: Project;
  projectId: number;
  groups: BreakdownGroup[];
  total: string;
  records: (EntryTimes & { duration: string; content: string })[];
}

export interface ReportView extends Frame {
  month: string;
  monthLabel: string;
  prevMonth: string;
  nextMonth: string;
  days: {
    date: string;
    day: number;
    week: string;
    total: string | null;
    short: boolean;
  }[];
  rows: {
    id: number;
    code: string;
    project: Project;
    total: string;
    cells: (string | null)[];
  }[];
  total: string;
  selected: Breakdown | null;
}

export interface Rule {
  key: string;
  label: string;
  enabled: boolean;
}

export type DayKind = 'off' | 'half' | 'hourly' | 'work';

export interface Exception {
  date: string;
  label: string;
  type: DayKind;
  leave: string | null;
  hours: string;
}

export interface Recurring {
  id: number;
  name: string;
  projectId: number;
  minutes: string;
  cycle: 'daily' | 'weekly' | 'monthly';
  /** 毎月の日 */
  arg: number;
  /** 毎週の曜日（1=月 .. 5=金） */
  weekdays: number[];
}

export interface ProjectRow extends Project {
  id: number;
  code: string;
}

export interface SettingsView extends Frame {
  rules: Rule[];
  work: string;
  urgentDays: number;
  from: string;
  to: string;
  exceptions: Exception[];
  exceptionTotal: number;
  recurrences: Recurring[];
  active: ProjectRow[];
  archived: (ProjectRow & { actual: string })[];
}

export interface BulkRow {
  id: number;
  title: string;
  projectId: number;
  importance: number;
  due: string;
  startDate: string;
  startType: 'on' | 'after';
  est: string;
  pinned: boolean;
  held: boolean;
  doneDate: string;
  isNew: boolean;
  /** 削除か完了の予定 */
  gone: boolean;
  changed: string[];
  forecast: Status[];
}

export interface BulkView extends Frame {
  state: 'open' | 'done';
  projectId: number | null;
  from: string;
  to: string;
  options: Option[];
  allProjects: (Option & { active: boolean })[];
  lateOnly: boolean;
  sort: string;
  rows: BulkRow[];
  lateNow: number;
  lateAfter: number;
}

export interface Cell {
  projectId: number;
  date: string;
}

export interface DetailRecord extends EntryTimes {
  duration: string;
  memo: string;
}

export interface DetailDay {
  date: string;
  label: string;
  total: string;
  adjust: string | null;
  records: DetailRecord[];
}

export interface Detail {
  id: number;
  today: string;
  title: string;
  projects: Option[];
  projectId: number;
  importance: number;
  due: string;
  startDate: string;
  startType: 'on' | 'after';
  pinned: boolean;
  done: string | null;
  doneDate: string;
  held: boolean;
  holdReason: string;
  resumeDate: string;
  memo: string;
  ticket: string;
  running: boolean;
  est: string;
  actual: string;
  adjust: string | null;
  /** 予定工数を超えた分 */
  over: string | null;
  end: string | null;
  status: Status[] | null;
  alloc: string[] | null;
  days: DetailDay[];
}

export interface TaskFilter {
  state: 'open' | 'done';
  projectId: number | null;
  /** null は今月、空文字は指定なし */
  from: string | null;
  to: string | null;
}
