(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

  const dom = {
    app: $("#app"),
    library: $("#library"),
    libraryToggle: $("#libraryToggle"),
    libraryResizer: $("#libraryResizer"),
    sidebarResizeHint: $("#sidebarResizeHint"),
    searchToggle: $("#searchToggle"),
    workspaceFilterBtn: $("#workspaceFilterBtn"),
    workspaceFilterPop: $("#workspaceFilterPop"),
    workspaceReviewPop: $("#workspaceReviewPop"),
    workspaceReviewOption: $("#workspaceReviewOption"),
    searchClear: $("#searchClear"),
    searchCloseBtn: $("#searchCloseBtn"),
    searchOverlay: $("#searchOverlay"),
    searchDialog: $("#searchDialog"),
    searchSummary: $("#searchSummary"),
    searchResults: $("#searchResults"),
    noteSearch: $("#noteSearch"),
    noteTree: $("#noteTree"),
    aiAccessBtn: $("#aiAccessBtn"),
    aiPop: $("#aiPop"),
    paper: $("#paper"),
    emptyPage: $("#emptyPage"),
    docTabs: $("#docTabs"),
    tabViewport: $("#docTabsViewport"),
    tabDropLine: $("#tabDropLine"),
    newTabBtn: $("#newTabBtn"),
    tabManagerBtn: $("#tabManagerBtn"),
    tabManagerPop: $("#tabManagerPop"),
    tabManagerCount: $("#tabManagerCount"),
    tabManagerList: $("#tabManagerList"),
    tabCloseOthersBtn: $("#tabCloseOthersBtn"),
    tabReopenBtn: $("#tabReopenBtn"),
    tabContextMenu: $("#tabContextMenu"),
    updatedMeta: $("#updatedMeta"),
    tagText: $("#tagText"),
    verifyBtn: $("#verifyBtn"),
    verifyIconUse: $("#verifyIconUse"),
    verifyPop: $("#verifyPop"),
    verifySealUse: $("#verifySealUse"),
    verifyActionBtn: $("#verifyActionBtn"),
    verifyForm: $("#verifyForm"),
    verifyBasisInput: $("#verifyBasisInput"),
    verifyReviewInput: $("#verifyReviewInput"),
    verifyFormError: $("#verifyFormError"),
    verifyEditTitleBtn: $("#verifyEditTitleBtn"),
    verifyCancelBtn: $("#verifyCancelBtn"),
    verifyKicker: $("#verifyKicker"),
    verifySummary: $("#verifySummary"),
    verifyNote: $("#verifyNote"),
    verifyBasisLabel: $("#verifyBasisLabel"),
    verifyBy: $("#verifyBy"),
    verifyTime: $("#verifyTime"),
    verifyReview: $("#verifyReview"),
    verifyBasis: $("#verifyBasis"),
    contextToggle: $("#contextToggle"),
    moreBtn: $("#moreBtn"),
    moreMenu: $("#moreMenu"),
    saveState: $("#saveState"),
    saveStateText: $("#saveStateText"),
    docScroller: $("#docScroller"),
    sheet: $("#sheet"),
    titleEl: $("#docTitle"),
    blocks: $("#blocks"),
    wordCount: $("#wordCount"),
    readTime: $("#readTime"),
    context: $("#context"),
    outlineList: $("#outlineList"),
    outlineCount: $("#outlineCount"),
    linksPanel: $("#linksPanel"),
    backlinkCount: $("#backlinkCount"),
    backlinksCaption: $("#backlinksCaption"),
    backlinksList: $("#backlinksList"),
    outlinePanel: $("#outlinePanel"),
    confirmDialog: $("#confirmDialog"),
    dialogTitle: $("#dialogTitle"),
    dialogDesc: $("#dialogDesc"),
    dialogConfirm: $("#dialogConfirm"),
    dialogCancel: $("#dialogCancel"),
    infoModal: $("#infoModal"),
    infoForm: $("#infoForm"),
    infoSummary: $("#infoSummary"),
    infoKind: $("#infoKind"),
    infoStatus: $("#infoStatus"),
    infoTags: $("#infoTags"),
    infoReviewAfter: $("#infoReviewAfter"),
    infoExpiresAt: $("#infoExpiresAt"),
    infoAppliesTo: $("#infoAppliesTo"),
    infoSources: $("#infoSources"),
    infoSupersededBy: $("#infoSupersededBy"),
    infoFormError: $("#infoFormError"),
    toast: $("#toast"),
  };

  const CHECK_ICON = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5l10 -10"></path></svg>';

  const INITIAL = {
    title: "把知识写进一张网",
    blocks: [
      {
        type: "lead",
        id: "lead",
        html: "一条笔记的价值，不只在于被写下的那一刻，更在于它以后还能被找到、被信任、被继续连接。",
      },
      { type: "heading", id: "truth", text: "先保存事实，再生长结构" },
      {
        type: "p",
        id: "p-truth",
        html: '在 note 里，<code class="inline-code">Markdown</code> 文件是唯一真源。索引、反向链接与图谱，都能从它重新长出来。',
      },
      {
        type: "p",
        id: "p-network",
        html: '当知识彼此连接，它就不再是孤立的摘录。<a class="wikilink" href="#" contenteditable="false" data-link="索引只是缓存">索引只是缓存</a> 会成为这张网里的另一条线索。',
      },
      { type: "heading", id: "verify", text: "可核实的知识" },
      {
        type: "p",
        id: "p-verify",
        html: "不是所有写下来的内容都同样可靠。给关键结论标注核实者、时间与依据，让它们在过期前被重新看见。",
      },
      {
        type: "tasks",
        id: "tasks-today",
        items: [
          { id: "task-1", done: true, html: "把笔记保存为普通的 Markdown 文件" },
          { id: "task-2", done: false, html: "为每条重要结论补上核实依据" },
        ],
      },
      {
        type: "quote",
        id: "quote-principle",
        html: "保存知识，而不是锁住知识。让未来的自己，仍能读懂今天的判断。",
      },
      { type: "heading", id: "ai", text: "让 AI 读懂同一份上下文" },
      {
        type: "p",
        id: "p-ai",
        html: 'AI 用同一套工具检索、读取和评审，而不是拥有另一份记忆。每次写入，都回到真实的 <code class="inline-code">Markdown</code> 文件。',
      },
      { type: "heading", id: "links", text: "让连接回到原文" },
      {
        type: "p",
        id: "p-links",
        html: '链接不是文末的目录，而是正文里自然长出的<strong>上下文</strong>。写下 <a class="wikilink" href="#" contenteditable="false" data-link="可信，才值得被检索">可信，才值得被检索</a>，它也成为对方的反向链接。',
      },
      {
        type: "p",
        id: "p-blocks",
        html: "需要整段引用时，用块引用把原句带过来；它保留出处，也提醒你在引用前核对对方的<em>时间与适用范围</em>。",
      },
      { type: "heading", id: "revisit", text: "给回看留一条小路" },
      {
        type: "p",
        id: "p-revisit",
        html: "知识库不是归档室，而是一条可以反复走的小路。给重要结论设一个<strong>复核日期</strong>，到期时让它们重新回到眼前。",
      },
      {
        type: "p",
        id: "p-review",
        html: '不必每天重读全部内容。先看需要评审的部分，再决定哪些继续信任、哪些<code class="inline-code">重新核实</code>、哪些仍是草稿。',
      },
      {
        type: "tasks",
        id: "tasks-garden",
        items: [
          { id: "task-3", done: true, html: "把「索引只是缓存」链接回原文" },
          { id: "task-4", done: false, html: "给可能过期的结论安排一次回看" },
          { id: "task-5", done: false, html: "给草稿分组补上标题" },
        ],
      },
      { type: "heading", id: "future", text: "写给未来的自己" },
      {
        type: "p",
        id: "p-future",
        html: "好的笔记不只服务今天，也服务半年后的你。写清楚<strong>结论、依据与适用范围</strong>，比堆满引用更重要。",
      },
      {
        type: "p",
        id: "p-closing",
        html: "当事实、连接与核实都能回到原文，这张网才真正属于你。慢一点写，常常回来看看。",
      },
      {
        type: "quote",
        id: "quote-future",
        html: "让每一句写下的判断，都能在需要时被找回、被理解、被重新确认。",
      },
    ],
  };

  const clone = (value) => JSON.parse(JSON.stringify(value));

  const verified = (basis) => ({
    by: "本人（人工核实）",
    shortBy: "本人",
    shortDate: "12 月 18 日",
    time: "2026-12-18 10:12",
    reviewDate: "2027-03-18",
    reviewDateShort: "2027 年 3 月 18 日",
    basis,
  });
  const L = (html) => ({ type: "lead", id: "lead", html });
  const P = (id, html) => ({ type: "p", id, html });
  const H = (id, text) => ({ type: "heading", id, text });
  const T = (id, items) => ({
    type: "tasks",
    id,
    items: items.map(([done, html], index) => ({ id: `${id}-${index + 1}`, done, html })),
  });
  const Q = (id, html) => ({ type: "quote", id, html });

  const NOTE_LIBRARY = {
    "knowledge-web": {
      title: INITIAL.title,
      tag: "设计原则",
      updated: "今天 10:24 更新",
      verified: verified("依据项目 README 与架构文档整理，概念与现有实现一致。"),
      backlinks: [
        {
          source: "每周回顾",
          type: "引用",
          quote: "“把本周写下的判断，放回它所属的那张网里。”",
          context: "来自「可核实的知识」",
        },
        {
          source: "设计决策记录",
          type: "块引用",
          quote: "“保存知识，而不是锁住知识。”",
          context: "引用了本文的一条原则",
        },
      ],
      blocks: INITIAL.blocks,
    },
    trusted: {
      title: "可信，才值得被检索",
      tag: "设计原则",
      updated: "今天 09:48 更新",
      verified: verified("依据项目 README 与架构文档中的信任评审规则整理。"),
      backlinks: [
        {
          source: "把知识写进一张网",
          type: "引用",
          quote: "“给关键结论标注核实者、时间与依据。”",
          context: "来自「可核实的知识」",
        },
      ],
      blocks: [
        L("检索解决的是找得到，信任解决的是能不能拿它做判断。"),
        H("source", "先问来源，再问相关性"),
        P("trusted-source", "一条结论即使与问题高度匹配，也不该自动被当作可靠事实。来源、核实者和适用时间，缺一不可。"),
        P("trusted-default", "默认搜索只返回可信、未过期且仍活跃的笔记，把把握不足的内容留在评审视图里。"),
        H("review", "让不确定性可见"),
        P("trusted-review", "信任不是永久标签。正文一旦变化，旧评审就失效，需要重新评审后再回到默认结果。"),
        T("trusted-tasks", [
          [true, "为每条重要结论写下来源与核实依据"],
          [false, "给可能过期的结论设置复核日期"],
        ]),
        Q("trusted-quote", "与其让 AI 自信地猜，不如让它诚实地说明不确定。"),
        H("context", "可信才进入上下文"),
        P("trusted-context", "因为进入上下文的每一条知识都会影响回答，筛选应该发生在检索之前。"),
      ],
    },
    "ai-first": {
      title: "让 AI 先搜索，再回答",
      tag: "工作方式",
      updated: "昨天 18:20 更新",
      verified: verified("依据项目 README 的 MCP 工具与真实会话验证记录整理。"),
      backlinks: [
        {
          source: "把知识写进一张网",
          type: "引用",
          quote: "“AI 用同一套工具检索、读取和评审。”",
          context: "来自「让 AI 读懂同一份上下文」",
        },
      ],
      blocks: [
        L("在回答之前，先去自己的知识库里找一找。"),
        H("search", "先检索，再生成"),
        P("ai-search", 'AI 通过 <code class="inline-code">note_search</code> 找到相关笔记，再用 <code class="inline-code">note_read</code> 读取完整上下文，而不是只凭记忆作答。'),
        P("ai-fallback", "如果知识库里没有足够依据，就直接说明不知道，并继续追问。"),
        H("source", "人和 AI 共用一份真源"),
        P("ai-source", "写入仍然经过 revision 校验与评审；AI 不维护第二份记忆，所有修改都回到 Markdown 文件。"),
        T("ai-tasks", [
          [true, "回答前先检索本地知识库"],
          [false, "引用笔记时附上来源"],
        ]),
        Q("ai-quote", "先找到依据，再组织语言。"),
      ],
    },
    decisions: {
      title: "设计决策记录",
      tag: "项目",
      updated: "12 月 17 日更新",
      verified: verified("记录本次界面改版已经确认的设计决定。"),
      backlinks: [],
      blocks: [
        L("把已经确认的选择写下来，让下一次修改有据可依。"),
        H("look", "只用黑白灰的深色界面"),
        P("decisions-dark", "文字、图标和状态都通过明度区分，不引入赤陶橙或其它彩色强调。"),
        H("scope", "编辑时只看到正文"),
        P("decisions-scope", "标签、核实、脉络和反向链接都放进阅读态，编辑界面只留下标题、正文与必要操作。"),
        T("decisions-tasks", [
          [true, "移除选中竖条与源码入口"],
          [true, "把笔记树改成悬停折叠"],
          [false, "补充其余页面"],
        ]),
        Q("decisions-quote", "少一点装饰，多一点可读的信息。"),
      ],
    },
    desktop: {
      title: "桌面端改版",
      tag: "项目",
      updated: "12 月 16 日更新",
      verified: verified("依据当前设计稿与已经确认的迭代反馈整理。"),
      backlinks: [],
      blocks: [
        L("把书写、整理和回看放在同一张安静的工作台上。"),
        H("goal", "这一版先解决什么"),
        P("desktop-goal", "先做好编辑页：打开就能写，阅读时再展开必要的上下文。"),
        T("desktop-tasks", [
          [true, "深色单色主题"],
          [true, "笔记树与多标签页"],
          [false, "图谱与评审页"],
        ]),
        Q("desktop-quote", "先让每天都会打开的页面变得顺手。"),
      ],
    },
    release: {
      title: "发布检查清单",
      tag: "项目",
      updated: "12 月 15 日更新",
      verified: verified("用于演示任务清单与多标签页切换。"),
      backlinks: [],
      blocks: [
        L("发布之前，把这几件事逐项确认。"),
        H("check", "检查"),
        T("release-tasks", [
          [true, "核心编辑流程可以走通"],
          [true, "空标题与还原操作有确认"],
          [false, "补充其余页面的交互"],
        ]),
        P("release-note", "这张清单只记录当前原型范围，不代表桌面安装包的发布检查。"),
      ],
    },
    weekly: {
      title: "每周回顾",
      tag: "记录",
      updated: "12 月 14 日更新",
      verified: verified("示例回顾记录，用于展示阅读态的引用与任务。"),
      backlinks: [],
      blocks: [
        L("这一周写下的内容，有多少还能在需要时被找到？"),
        H("done", "写完与回看"),
        P("weekly-p", "把零散的记录放回它所属的分组，也给暂时用不到的内容一个归档的位置。"),
        T("weekly-tasks", [
          [true, "整理设计原则分组"],
          [false, "为三条结论补上复核日期"],
        ]),
        Q("weekly-quote", "把本周写下的判断，放回它所属的那张网里。"),
      ],
    },
  };

  const notes = {};
  for (const [id, definition] of Object.entries(NOTE_LIBRARY)) {
    const blocks = clone(definition.blocks);
    const kind = id === "weekly" ? "log" : definition.tag === "项目" ? "project" : "knowledge";
    notes[id] = {
      id,
      title: definition.title,
      tag: definition.tag,
      updated: definition.updated,
      verified: clone(definition.verified),
      reviewRequired: id === "ai-first" || id === "decisions",
      backlinks: clone(definition.backlinks),
      blocks,
      meta: {
        summary: "",
        kind,
        status: "active",
        tags: [definition.tag],
        appliesTo: [],
        sources: [],
        reviewAfter: definition.verified?.reviewDate || "",
        expiresAt: "",
        supersededBy: "",
      },
      saved: { title: definition.title, blocks: clone(blocks), markdown: blocksToMarkdown(blocks), trusted: true },
    };
  }

  const LIBRARY_WIDTH = { default: 220, min: 180, max: 340, hideBelow: 156, step: 16 };
  const BLANK_TAB_PREFIX = "__blank__";
  const GRAPH_TAB_ID = "__graph__";
  const AUTOSAVE_DELAY = 600;
  const SAVE_FEEDBACK_DELAY = 360;
  let blankTabSeq = 0;
  const isBlankTab = (id) => typeof id === "string" && id.startsWith(BLANK_TAB_PREFIX);
  const isGraphTab = (id) => id === GRAPH_TAB_ID;
  const nextBlankTabId = () => {
    blankTabSeq += 1;
    return `${BLANK_TAB_PREFIX}${blankTabSeq}`;
  };

  const state = {
    notes,
    tabs: ["knowledge-web", "trusted", "ai-first"],
    closedTabs: [],
    tabDrag: null,
    suppressTabClick: false,
    tabContextTrigger: null,
    activeTabId: "knowledge-web",
    lastEditorTabId: "knowledge-web",
    mode: "edit",
    activeTab: "outline",
    activeHeading: "truth",
    contextOpen: true,
    searchOpen: false,
    searchEntries: [],
    searchSelected: -1,
    searchReturnFocus: null,
    libraryWidth: LIBRARY_WIDTH.default,
    libraryDrag: null,
    view: "editor",
    noteFilter: "all",
    treeOpenBeforeFilter: null,
    modal: null,
    modalReturnFocus: null,
    savingIds: new Map(),
    autoSaveTimer: null,
    previousFocus: null,
    pendingDialogAction: null,
    toastTimer: null,
  };

  function activeNote() {
    return state.notes[state.activeTabId];
  }

  function noteMetaFor(note) {
    if (!note.meta) {
      const tags =
        note.tag && note.tag !== "未分组"
          ? note.tag.split(/\s*·\s*/).filter(Boolean)
          : note.tag
            ? [note.tag]
            : [];
      note.meta = {
        summary: "",
        kind: "knowledge",
        status: "active",
        tags,
        appliesTo: [],
        sources: [],
        reviewAfter: note.verified?.reviewDate || "",
        expiresAt: "",
        supersededBy: "",
      };
    }
    return note.meta;
  }

  function findNoteByTitle(title) {
    const wanted = String(title || "").trim();
    if (!wanted) return null;
    return Object.values(state.notes).find((note) => (note.title.trim() || "未命名笔记") === wanted) || null;
  }

  const NOTE_KIND_LABELS = {
    knowledge: "知识 knowledge",
    project: "项目 project",
    log: "日志 log",
  };

  const NOTE_STATUS_LABELS = {
    active: "活跃 active",
    deprecated: "已弃用 deprecated",
    archived: "已归档 archived",
  };

  /* ─────────────────────────  App pages (图谱 / 通知 / 设置)  ───────────────────────── */

  const PAGE_NAMES = ["graph"];
  const MODAL_NAMES = ["notifications", "settings", "info", "verify"];
  const NAV_MODAL_NAMES = ["notifications", "settings"];
  const REVIEW_NOTE_IDS = new Set(["ai-first", "decisions"]);
  const NOTE_FILTER_LABELS = {
    all: "全部笔记",
    review: "仅显示评审",
    due: "待复核",
    unverified: "未核实",
    expired: "已过期",
    inactive: "非活跃",
    link: "断链/引用",
  };
  const NOTE_FILTER_EMPTY = {
    review: { title: "没有需要评审的笔记", copy: "所有笔记目前都无需复核或重新确认。" },
    due: { title: "没有待复核的笔记", copy: "需要重新确认依据或已到复核日期的笔记会出现在这里。" },
    unverified: { title: "没有未核实的笔记", copy: "新建草稿或尚未完成个人核实的笔记会出现在这里。" },
    expired: { title: "没有已过期的笔记", copy: "超过有效期、需要更新依据或重新核实的笔记会出现在这里。" },
    inactive: { title: "没有非活跃的笔记", copy: "归档、已弃用或被其它笔记替代的笔记会出现在这里。" },
    link: { title: "没有断链的笔记", copy: "正文引用了不存在的笔记时，会在这里标出对应笔记。" },
  };
  const GRAPH_STARS = [
    { id: "knowledge-web", x: 0, y: 0, z: 0 },
    { id: "trusted", x: -0.72, y: -0.38, z: 0.32 },
    { id: "ai-first", x: 0.38, y: -0.68, z: -0.42 },
    { id: "decisions", x: 0.7, y: 0.04, z: 0.3 },
    { id: "weekly", x: -0.5, y: 0.64, z: -0.36 },
    { id: "desktop", x: 1.03, y: -0.5, z: -0.58 },
    { id: "release", x: 0.94, y: 0.62, z: 0.56 },
  ];
  const GRAPH_EDGES = [
    { a: "knowledge-web", b: "trusted", type: "引用" },
    { a: "knowledge-web", b: "ai-first", type: "引用" },
    { a: "knowledge-web", b: "decisions", type: "块引用" },
    { a: "knowledge-web", b: "weekly", type: "引用" },
  ];
  const GRAPH_DUST = (() => {
    let seed = 0x9e3779b9;
    const random = () => {
      seed += 0x6d2b79f5;
      let value = seed;
      value = Math.imul(value ^ (value >>> 15), value | 1);
      value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
      return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
    };
    return Array.from({ length: 72 }, () => ({
      x: (random() * 2 - 1) * 2.35,
      y: (random() * 2 - 1) * 1.7,
      z: (random() * 2 - 1) * 1.6,
      size: 0.5 + random(),
      alpha: 0.1 + random() * 0.22,
    }));
  })();
  const GRAPH_ZOOM_MIN = 0.72;
  const GRAPH_ZOOM_MAX = 1.36;
  const GRAPH_SPREAD = 290;
  const GRAPH_TAU = Math.PI * 2;
  const graphView = {
    yaw: -0.3,
    pitch: 0.17,
    zoom: 1,
    hoverId: "",
    keyId: "",
    dragging: false,
    dragMoved: false,
    pointerId: null,
    lastX: 0,
    lastY: 0,
    rafId: null,
    lastFrame: 0,
    nodes: [],
    nodeButtons: new Map(),
    reducedMotion: window.matchMedia("(prefers-reduced-motion: reduce)"),
  };
  const pageState = {
    graph: { selected: null },
    notifications: {
      filter: "all",
      items: [
        {
          id: "notice-inspection",
          group: "今天",
          kind: "巡检摘要",
          time: "09:30",
          title: "2 条笔记需要重新评审",
          body: "每日巡检已完成，没有发现断链、重复块 ID 或索引异常。",
          action: "显示评审笔记",
          target: "filter:review",
          unread: true,
        },
        {
          id: "notice-recheck",
          group: "更早",
          kind: "复核提醒",
          time: "昨天 18:00",
          title: "《设计决策记录》的正文在上次评审后有更新",
          body: "旧的可信结论已失效，请重新确认依据后再提升为可信。",
          action: "打开笔记",
          target: "note:decisions",
          unread: true,
        },
        {
          id: "notice-schedule",
          group: "更早",
          kind: "后台巡检",
          time: "周一 08:15",
          title: "每日巡检已开启",
          body: "每天 09:30 检查待复核、已过期、断链与索引健康；通知只显示摘要。",
          action: "查看巡检设置",
          target: "settings:inspect",
          unread: false,
        },
        {
          id: "notice-ai",
          group: "更早",
          kind: "AI 访问",
          time: "上周五",
          title: "AI 访问仍为只读",
          body: "本地 stdio 与本机 HTTP 均未开启，AI 访问卡片显示为「只读 · 本机 MCP」。",
          action: "查看访问设置",
          target: "settings:mcp",
          unread: false,
        },
      ],
    },
    settings: {
      tab: "mcp",
      stdio: false,
      http: false,
      write: false,
      port: "7420",
      tokenRotations: 0,
      inspectEnabled: true,
      inspectTime: "09:30",
      scopes: { due: true, links: true, blocks: true, index: true },
      systemNotify: true,
      autostart: false,
      runningInspect: false,
      generation: 24,
      lastCheck: "今天 10:24",
      rebuilding: false,
      indexIssues: 0,
    },
  };

  /* ─────────────────────────  Markdown bridges  ───────────────────────── */

  function escapeHtml(value) {
    return String(value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function inlineHtmlToMarkdown(html) {
    const template = document.createElement("template");
    template.innerHTML = html || "";
    const walk = (node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        return (node.nodeValue || "").replace(/\u00a0/g, " ");
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return "";
      const tag = node.tagName.toLowerCase();
      const inner = Array.from(node.childNodes).map(walk).join("");
      switch (tag) {
        case "br":
          return "\n";
        case "strong":
        case "b":
          return inner.trim() ? `**${inner}**` : inner;
        case "em":
        case "i":
          return inner.trim() ? `*${inner}*` : inner;
        case "code":
          return "`" + inner.replace(/`/g, "'") + "`";
        case "a": {
          if (node.classList.contains("wikilink") || node.dataset.link) {
            return `[[${node.dataset.link || node.textContent || inner}]]`;
          }
          const href = node.getAttribute("href") || "";
          return href ? `[${inner}](${href})` : inner;
        }
        case "div":
        case "p":
          return `\n${inner}`;
        default:
          return inner;
      }
    };
    return Array.from(template.content.childNodes)
      .map(walk)
      .join("")
      .replace(/\u00a0/g, " ")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  }

  function blocksToMarkdown(blocks) {
    return blocks
      .map((block) => {
        switch (block.type) {
          case "heading":
            return block.text.trim() ? `## ${block.text.trim().replace(/\n+/g, " ")}` : "";
          case "tasks":
            return block.items
              .map((item) => `- [${item.done ? "x" : " "}] ${inlineHtmlToMarkdown(item.html).replace(/\n+/g, " ")}`.trimEnd())
              .join("\n");
          case "quote": {
            const text = inlineHtmlToMarkdown(block.html);
            return text
              .split("\n")
              .map((line) => `> ${line}`.trimEnd())
              .join("\n");
          }
          default:
            return inlineHtmlToMarkdown(block.html);
        }
      })
      .filter((part) => part.trim() !== "")
      .join("\n\n")
      .trim();
  }

  /* ─────────────────────────  Safe inline HTML  ───────────────────────── */

  function safeInlineHtml(html) {
    const template = document.createElement("template");
    template.innerHTML = html || "";

    const clean = (node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        return document.createTextNode((node.nodeValue || "").replace(/\u200b/g, ""));
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return null;
      const tag = node.tagName;
      if (tag === "BR") return document.createElement("br");
      if (tag === "A") {
        const label = (node.textContent || node.dataset.link || "").trim();
        if (!label) return null;
        const link = document.createElement("a");
        link.className = "wikilink";
        link.setAttribute("href", "#");
        link.setAttribute("contenteditable", "false");
        link.dataset.link = node.dataset.link || label;
        link.textContent = label;
        return link;
      }
      if (tag === "CODE") {
        const code = document.createElement("code");
        code.className = "inline-code";
        code.textContent = node.textContent || "";
        return code;
      }

      const fragment = document.createDocumentFragment();
      Array.from(node.childNodes).forEach((child) => {
        const cleaned = clean(child);
        if (cleaned) fragment.appendChild(cleaned);
      });

      if (tag === "STRONG" || tag === "B") {
        const el = document.createElement("strong");
        el.appendChild(fragment);
        return el;
      }
      if (tag === "EM" || tag === "I") {
        const el = document.createElement("em");
        el.appendChild(fragment);
        return el;
      }
      if (tag === "DIV" || tag === "P") {
        const wrap = document.createDocumentFragment();
        wrap.appendChild(document.createElement("br"));
        wrap.appendChild(fragment);
        return wrap;
      }
      if (tag === "SPAN") {
        const style = (node.getAttribute("style") || "").toLowerCase();
        const weight = node.style.fontWeight || "";
        const isBold = style.includes("font-weight:bold") || style.includes("font-weight: bold") || Number(weight) >= 600;
        const isItalic = style.includes("font-style:italic") || style.includes("font-style: italic") || node.style.fontStyle === "italic";
        if (isBold) {
          const el = document.createElement("strong");
          el.appendChild(fragment);
          return el;
        }
        if (isItalic) {
          const el = document.createElement("em");
          el.appendChild(fragment);
          return el;
        }
      }
      return fragment;
    };

    const output = document.createElement("div");
    Array.from(template.content.childNodes).forEach((child) => {
      const cleaned = clean(child);
      if (cleaned) output.appendChild(cleaned);
    });
    return output.innerHTML;
  }

  function plainText(html) {
    const template = document.createElement("template");
    template.innerHTML = html || "";
    return (template.content.textContent || "").replace(/\u00a0/g, " ");
  }

  /* ─────────────────────────  Reading + writing the document  ───────────────────────── */

  function editableFor(id) {
    return dom.blocks.querySelector(`[data-id="${CSS.escape(id)}"][data-editable="true"]`);
  }

  function syncFromDOM() {
    const note = activeNote();
    if (!note) return;
    note.title = dom.titleEl.innerText.replace(/\r?\n/g, " ").replace(/\u00a0/g, "");
    for (const block of note.blocks) {
      if (block.type === "heading") {
        const el = editableFor(block.id);
        if (el) {
          block.text = el.innerText.replace(/\r?\n/g, " ").replace(/\u00a0/g, " ");
        }
      } else if (block.type === "tasks") {
        for (const item of block.items) {
          const li = dom.blocks.querySelector(`.task[data-task-id="${CSS.escape(item.id)}"]`);
          if (!li) continue;
          const textEl = $(".task-text", li);
          item.done = li.classList.contains("is-done");
          item.html = safeInlineHtml(textEl.innerHTML);
        }
      } else {
        const el = editableFor(block.id);
        if (el) block.html = safeInlineHtml(el.innerHTML);
      }
    }
  }

  function isDirty() {
    const note = activeNote();
    return note ? isNoteDirty(note) : false;
  }

  function isNoteDirty(note) {
    if (note.title.trim() !== note.saved.title.trim()) return true;
    return blocksToMarkdown(note.blocks) !== note.saved.markdown;
  }

  function bodyDiffersFromSaved(note = activeNote()) {
    return note ? blocksToMarkdown(note.blocks) !== note.saved.markdown : false;
  }

  const pad2 = (value) => String(value).padStart(2, "0");

  function localIsoDate(date = new Date()) {
    return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
  }

  function addLocalDays(days, from = new Date()) {
    const date = new Date(from.getFullYear(), from.getMonth(), from.getDate());
    date.setDate(date.getDate() + days);
    return date;
  }

  function parseIsoDate(value) {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value || "");
    if (!match) return null;
    const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    if (
      date.getFullYear() !== Number(match[1]) ||
      date.getMonth() !== Number(match[2]) - 1 ||
      date.getDate() !== Number(match[3])
    ) {
      return null;
    }
    return date;
  }

  function formatTimestamp(date) {
    return `${localIsoDate(date)} ${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  }

  function formatChineseDate(value) {
    const date = parseIsoDate(value);
    return date ? `${date.getFullYear()} 年 ${date.getMonth() + 1} 月 ${date.getDate()} 日` : value;
  }

  const VERIFY_ICONS = {
    trusted: "icons.svg#ic-tabler-shield-check-filled",
    review: "icons.svg#ic-tabler-shield-exclamation-outline",
    unverified: "icons.svg#ic-tabler-shield-plus-outline",
  };

  const VERIFY_SEAL_ICONS = {
    trusted: "icons.svg#ic-tabler-shield-check-outline",
    review: "icons.svg#ic-tabler-shield-exclamation-outline",
    unverified: "icons.svg#ic-tabler-shield-plus-outline",
  };

  const TRUST_COPY = {
    trusted: {
      title: "可信",
      aria: "核实状态：已核实，可信。打开核实与信任信息",
      kicker: "可信",
      summary: "这条笔记已经核实",
      status: "可信",
    },
    review: {
      title: "待重新评审",
      aria: "核实状态：正文有改动，待重新评审。打开核实与信任信息",
      kicker: "待重新评审",
      summary: "正文有改动，信任待重新评审",
      status: "待重新评审",
    },
    unverified: {
      title: "未核实",
      aria: "核实状态：未核实。打开核实与信任信息",
      kicker: "未核实",
      summary: "这篇笔记尚未核实",
      status: "未核实",
    },
  };

  function trustStateFor(note) {
    if (!note || !note.verified) return "unverified";
    return note.saved.trusted === true && !bodyDiffersFromSaved(note) ? "trusted" : "review";
  }

  function updateTrustUI() {
    const note = activeNote();
    if (!note) return;
    const status = trustStateFor(note);
    const copy = TRUST_COPY[status];
    dom.verifyBtn.dataset.trust = status;
    dom.verifyIconUse.setAttribute("href", VERIFY_ICONS[status]);
    dom.verifyBtn.title = copy.title;
    dom.verifyBtn.setAttribute("aria-label", copy.aria);
    dom.verifyPop.dataset.trust = status;
    dom.verifySealUse.setAttribute("href", VERIFY_SEAL_ICONS[status]);
    dom.verifyKicker.textContent = copy.kicker;
    dom.verifySummary.textContent = copy.summary;
    dom.verifyBasisLabel.textContent = status === "review" ? "上次核实依据" : "核实依据";
    dom.verifyBasis.classList.toggle("is-empty", status === "unverified");
    dom.verifyNote.hidden = status === "trusted";
    dom.verifyNote.textContent =
      status === "review"
        ? "正文变化会使信任失效，核实日期不会自动更新。个人核实后会更新核实记录，并恢复可信状态。"
        : "个人核实后会记录本人、核实时间与依据，并据此安排下次复核。";
    dom.verifyActionBtn.classList.toggle("is-primary", status !== "trusted");
    if (dom.noteTree) applyNoteFilter();
  }

  function resetVerifyForm() {
    dom.verifyBasisInput.value = "";
    dom.verifyBasisInput.removeAttribute("aria-invalid");
    const today = new Date();
    dom.verifyReviewInput.min = localIsoDate(addLocalDays(1, today));
    dom.verifyReviewInput.value = localIsoDate(addLocalDays(90, today));
    dom.verifyReviewInput.removeAttribute("aria-invalid");
    dom.verifyFormError.textContent = "";
    dom.verifyFormError.hidden = true;
    dom.verifyEditTitleBtn.hidden = true;
  }

  function openPersonalVerifyModal() {
    if (!activeNote()) return;
    openAppModal("verify", { returnFocus: dom.verifyBtn });
  }

  function setVerifyFormError(message, field = null) {
    dom.verifyFormError.textContent = message;
    dom.verifyFormError.hidden = false;
    if (field) field.setAttribute("aria-invalid", "true");
  }

  function clearVerifyErrors() {
    dom.verifyBasisInput.removeAttribute("aria-invalid");
    dom.verifyReviewInput.removeAttribute("aria-invalid");
    dom.verifyFormError.hidden = true;
    dom.verifyFormError.textContent = "";
    dom.verifyEditTitleBtn.hidden = true;
  }

  function submitPersonalVerification() {
    const note = activeNote();
    if (!note) return;
    clearVerifyErrors();
    const basis = dom.verifyBasisInput.value.replace(/\s+/g, " ").trim();
    const reviewDate = dom.verifyReviewInput.value;
    if (!basis) {
      setVerifyFormError("请填写核实依据。", dom.verifyBasisInput);
      dom.verifyBasisInput.focus({ preventScroll: true });
      return;
    }
    if (!parseIsoDate(reviewDate) || reviewDate <= localIsoDate()) {
      setVerifyFormError("下次复核日期需要晚于今天。", dom.verifyReviewInput);
      dom.verifyReviewInput.focus({ preventScroll: true });
      return;
    }
    syncFromDOM();
    if (isDirty() && !saveNote({ auto: true })) {
      setVerifyFormError("标题为空，无法保存正文。请先填写标题，再进行个人核实。");
      dom.verifyEditTitleBtn.hidden = false;
      dom.verifyEditTitleBtn.focus({ preventScroll: true });
      return;
    }
    const now = new Date();
    note.verified = {
      by: "本人（人工核实）",
      shortBy: "本人",
      shortDate: `${now.getMonth() + 1} 月 ${now.getDate()} 日`,
      time: formatTimestamp(now),
      reviewDate,
      reviewDateShort: formatChineseDate(reviewDate),
      basis,
    };
    noteMetaFor(note).reviewAfter = reviewDate;
    note.reviewRequired = false;
    note.saved.trusted = true;
    renderNoteMeta();
    applyNoteFilter();
    updateTrustUI();
    closeAppModals();
    showToast("已完成个人核实");
  }

  /* Note metadata */

  function splitTagInput(value) {
    const seen = new Set();
    const tags = [];
    for (const part of String(value || "").split(/[,，]+/)) {
      const tag = part.trim();
      if (!tag) continue;
      const key = tag.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      tags.push(tag);
    }
    return tags;
  }

  function splitLineInput(value) {
    return String(value || "")
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
  }

  function clearInfoError() {
    if (!dom.infoFormError) return;
    dom.infoFormError.textContent = "";
    dom.infoFormError.hidden = true;
    for (const field of [
      dom.infoReviewAfter,
      dom.infoExpiresAt,
      dom.infoSupersededBy,
      dom.infoTags,
    ]) {
      if (field) field.removeAttribute("aria-invalid");
    }
  }

  function setInfoError(message, field = null) {
    if (!dom.infoFormError) return;
    dom.infoFormError.textContent = message;
    dom.infoFormError.hidden = false;
    if (field) {
      field.setAttribute("aria-invalid", "true");
      field.focus({ preventScroll: true });
    }
  }

  function resetInfoForm() {
    const note = activeNote();
    if (!note || !dom.infoForm) return;
    const meta = noteMetaFor(note);
    dom.infoSummary.value = meta.summary || "";
    dom.infoKind.value = meta.kind || "knowledge";
    dom.infoStatus.value = meta.status || "active";
    dom.infoTags.value = (meta.tags || []).join(", ");
    dom.infoReviewAfter.value = meta.reviewAfter || "";
    dom.infoExpiresAt.value = meta.expiresAt || "";
    dom.infoAppliesTo.value = (meta.appliesTo || []).join("\n");
    dom.infoSources.value = (meta.sources || []).join("\n");
    if (dom.infoSupersededBy) {
      dom.infoSupersededBy.innerHTML =
        `<option value="">无</option>` +
        Object.values(state.notes)
          .filter((entry) => entry.id !== note.id)
          .map(
            (entry) =>
              `<option value="${escapeHtml(entry.id)}">${escapeHtml(entry.title.trim() || "未命名笔记")}</option>`
          )
          .join("");
      dom.infoSupersededBy.value = meta.supersededBy || "";
    }
    clearInfoError();
  }

  function submitInfoForm(event) {
    event.preventDefault();
    const note = activeNote();
    if (!note) return;
    clearInfoError();
    const reviewAfter = dom.infoReviewAfter.value.trim();
    const expiresAt = dom.infoExpiresAt.value.trim();
    if (reviewAfter && !parseIsoDate(reviewAfter)) {
      setInfoError("复核日期格式应为 YYYY-MM-DD。", dom.infoReviewAfter);
      return;
    }
    if (expiresAt && !parseIsoDate(expiresAt)) {
      setInfoError("失效日期格式应为 YYYY-MM-DD。", dom.infoExpiresAt);
      return;
    }
    const supersededBy = dom.infoSupersededBy?.value || "";
    if (supersededBy && (!state.notes[supersededBy] || supersededBy === note.id)) {
      setInfoError("替代笔记必须是库中另一篇有效笔记。", dom.infoSupersededBy);
      return;
    }
    const meta = noteMetaFor(note);
    const tags = splitTagInput(dom.infoTags.value);
    meta.summary = dom.infoSummary.value.trim();
    meta.kind = ["knowledge", "project", "log"].includes(dom.infoKind.value)
      ? dom.infoKind.value
      : "knowledge";
    meta.status = ["active", "deprecated", "archived"].includes(dom.infoStatus.value)
      ? dom.infoStatus.value
      : "active";
    meta.tags = tags;
    meta.appliesTo = splitLineInput(dom.infoAppliesTo.value);
    meta.sources = splitLineInput(dom.infoSources.value);
    meta.reviewAfter = reviewAfter;
    meta.expiresAt = expiresAt;
    meta.supersededBy = supersededBy;
    note.tag = tags.join(" · ") || "未分组";
    note.updated = "刚刚更新";
    if (note.verified) {
      note.verified.reviewDate = reviewAfter || "未安排";
      note.verified.reviewDateShort = reviewAfter ? formatChineseDate(reviewAfter) : "未安排";
    }
    renderNoteMeta();
    renderTabs();
    updateTrustUI();
    closeAppModals();
    applyNoteFilter();
    showToast("已保存笔记信息与时效");
  }

  function initInfoModal() {
    if (!dom.infoForm) return;
    dom.infoForm.addEventListener("submit", submitInfoForm);
    dom.infoForm.addEventListener("input", clearInfoError);
    dom.infoForm.addEventListener("change", clearInfoError);
  }

  function countCharacters() {
    const note = activeNote();
    if (!note) return 0;
    let text = note.title;
    for (const block of note.blocks) {
      if (block.type === "heading") text += block.text;
      else if (block.type === "tasks") {
        for (const item of block.items) text += plainText(item.html);
      } else {
        text += plainText(block.html);
      }
    }
    return text.replace(/\s+/g, "").length;
  }

  function updateWordCount() {
    const count = countCharacters();
    dom.wordCount.textContent = `约 ${count} 字`;
    dom.readTime.textContent = `约 ${Math.max(1, Math.ceil(count / 360))} 分钟`;
  }

  function updateDirtyUI() {
    const note = activeNote();
    if (!note) return;
    const dirty = isDirty();
    const saving = state.savingIds.has(note.id);
    const untitled = !note.title.trim();
    dom.saveState.classList.toggle("is-saving", saving);
    dom.saveState.classList.toggle("is-dirty", dirty && !saving);
    dom.saveStateText.textContent = saving
      ? "正在保存到本地…"
      : untitled && dirty
        ? "填写标题后自动保存"
        : dirty
          ? "正在自动保存…"
          : "已保存到本地";
    updateWordCount();
    updateTrustUI();
  }

  function blockMarkup(block) {
    switch (block.type) {
      case "lead":
        return `<p class="doc-lede" data-id="${escapeHtml(block.id)}" data-editable="true" spellcheck="false">${block.html || "<br>"}</p>`;
      case "p":
        return `<p class="block-p" data-id="${escapeHtml(block.id)}" data-editable="true" spellcheck="false">${block.html || "<br>"}</p>`;
      case "heading":
        return `<div class="heading-row" data-id="${escapeHtml(block.id)}"><h2 class="block-h2" data-id="${escapeHtml(block.id)}" data-editable="true" spellcheck="false">${escapeHtml(block.text)}</h2></div>`;
      case "tasks":
        return (
          `<ul class="task-list" data-id="${escapeHtml(block.id)}">` +
          block.items
            .map(
              (item) =>
                `<li class="task${item.done ? " is-done" : ""}" data-task-id="${escapeHtml(item.id)}">` +
                `<button class="task-box" type="button" role="checkbox" aria-checked="${item.done}" aria-label="${item.done ? "标记为未完成" : "标记为已完成"}：${escapeHtml(plainText(item.html))}">${CHECK_ICON}</button>` +
                `<span class="task-text" data-task-id="${escapeHtml(item.id)}" data-editable="true" spellcheck="false">${item.html || "<br>"}</span>` +
                `</li>`
            )
            .join("") +
          `</ul>`
        );
      case "quote":
        return `<figure class="pullquote" data-id="${escapeHtml(block.id)}"><blockquote class="block-quote" data-id="${escapeHtml(block.id)}" data-editable="true" spellcheck="false">${block.html || "<br>"}</blockquote></figure>`;
      default:
        return "";
    }
  }

  function renderBlocks() {
    dom.blocks.innerHTML = activeNote().blocks.map(blockMarkup).join("");
  }

  function setEditability() {
    const canEdit = state.mode === "edit";
    dom.titleEl.setAttribute("contenteditable", canEdit ? "true" : "false");
    dom.titleEl.setAttribute("spellcheck", "false");
    $$("[data-editable]", dom.blocks).forEach((el) => {
      el.setAttribute("contenteditable", canEdit ? "true" : "false");
    });
    $$(".task-box", dom.blocks).forEach((button) => {
      button.disabled = !canEdit;
    });
  }

  function setModeUI() {
    $$(".mode-btn").forEach((button) => {
      const active = button.dataset.mode === state.mode;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", active ? "true" : "false");
    });
  }

  function renderOutline() {
    const headings = activeNote().blocks.filter((block) => block.type === "heading");
    dom.outlineCount.textContent = `${headings.length} 节`;
    if (!headings.length) {
      dom.outlineList.innerHTML = '<p class="outline-empty">还没有小节标题。写下「## 标题」，它就会出现在这里。</p>';
      return;
    }
    if (!headings.some((heading) => heading.id === state.activeHeading)) {
      state.activeHeading = headings[0].id;
    }
    dom.outlineList.innerHTML = headings
      .map(
        (heading) =>
          `<button class="outline-item${heading.id === state.activeHeading ? " is-active" : ""}" type="button" data-target="${escapeHtml(heading.id)}" aria-current="${heading.id === state.activeHeading ? "location" : "false"}">${escapeHtml(heading.text.trim() || "无标题小节")}</button>`
      )
      .join("");
  }

  function updateOutlineLabels() {
    const headings = activeNote().blocks.filter((block) => block.type === "heading");
    if (headings.length !== $$(".outline-item", dom.outlineList).length) {
      renderOutline();
      return;
    }
    for (const heading of headings) {
      const button = dom.outlineList.querySelector(`.outline-item[data-target="${CSS.escape(heading.id)}"]`);
      if (button) button.textContent = heading.text.trim() || "无标题小节";
    }
  }

  function setActiveOutline(id) {
    state.activeHeading = id;
    $$(".outline-item", dom.outlineList).forEach((button) => {
      const active = button.dataset.target === id;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-current", active ? "location" : "false");
    });
  }

  function updateNoteTreeTitle(note = activeNote()) {
    const title = note.title.trim() || "未命名笔记";
    const row = $(`.note-row[data-note="${CSS.escape(note.id)}"]`, dom.noteTree);
    if (row) row.title = title;
    const label = row ? $(".note-title", row) : null;
    if (label && label.textContent !== title) label.textContent = title;
    renderTabs();
  }

  function syncTreeSelection() {
    $$(".note-row", dom.noteTree).forEach((row) => {
      const current = row.dataset.note === state.activeTabId;
      row.classList.toggle("is-current", current);
      if (current) row.setAttribute("aria-current", "true");
      else row.removeAttribute("aria-current");
    });
  }

  const CLOSE_ICON = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"></path></svg>';

  function revealActiveTab() {
    const active = $(".doc-tab.is-active", dom.tabViewport);
    if (active) active.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  const CHECK_MARK = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5l10 -10"></path></svg>';

  function tabTitle(id) {
    if (isBlankTab(id)) return "空标签页";
    if (isGraphTab(id)) return "链接图谱";
    return state.notes[id]?.title?.trim() || "未命名笔记";
  }

  function renderTabs() {
    dom.tabViewport.classList.remove("single-tab");
    dom.tabViewport.innerHTML = state.tabs
      .map((id) => {
        const active = id === state.activeTabId;
        const blank = isBlankTab(id);
        const graph = isGraphTab(id);
        const title = tabTitle(id);
        return (
          `<div class="doc-tab${active ? " is-active" : ""}${blank ? " is-blank-tab" : ""}${graph ? " is-graph-tab" : ""}" data-tab-id="${escapeHtml(id)}">` +
          `<button class="doc-tab-select" type="button" role="tab" aria-selected="${active}" data-tab-target="${escapeHtml(id)}" title="${escapeHtml(title)}"><span class="doc-tab-title">${escapeHtml(title)}</span></button>` +
          `<button class="doc-tab-close" type="button" aria-label="关闭 ${escapeHtml(title)}" title="关闭标签页" data-tab-close="${escapeHtml(id)}">${CLOSE_ICON}</button>` +
          `</div>`
        );
      })
      .join("");
    if (!dom.tabManagerPop.hidden) renderTabManager();
    requestAnimationFrame(revealActiveTab);
  }

  function renderTabManager() {
    dom.tabManagerCount.textContent = `${state.tabs.length} 个已打开`;
    if (!state.tabs.length) dom.tabManagerList.innerHTML = '<p class="tab-manager-empty">还没有打开的标签页。新建一篇，或从左侧笔记树打开已有笔记。</p>';
    else dom.tabManagerList.innerHTML = state.tabs
      .map((id) => {
        const active = id === state.activeTabId;
        const title = tabTitle(id);
        return (
          `<div class="tab-manager-row${active ? " is-active" : ""}" role="listitem" data-manager-row="${escapeHtml(id)}">` +
          `<button class="tab-manager-open" type="button" data-manage-open="${escapeHtml(id)}" title="${escapeHtml(title)}">` +
          `<span class="tab-manager-mark" aria-hidden="true">${active ? CHECK_MARK : ""}</span>` +
          `<span class="tab-manager-name">${escapeHtml(title)}</span>` +
          `</button>` +
          `<button class="tab-manager-close" type="button" data-manage-close="${escapeHtml(id)}" aria-label="关闭 ${escapeHtml(title)}" title="关闭标签页">${CLOSE_ICON}</button>` +
          `</div>`
        );
      })
      .join("");
    dom.tabCloseOthersBtn.disabled = state.tabs.length <= 1;
    dom.tabReopenBtn.disabled = state.closedTabs.length === 0;
  }

  function positionTabManager() {
    const rect = dom.tabManagerBtn.getBoundingClientRect();
    const width = dom.tabManagerPop.offsetWidth || 286;
    const left = Math.min(Math.max(8, rect.right - width), window.innerWidth - width - 8);
    dom.tabManagerPop.style.left = `${Math.round(left)}px`;
  }

  function openTabManager() {
    closeAllPopovers();
    renderTabManager();
    positionTabManager();
    openPopover(dom.tabManagerPop, dom.tabManagerBtn, { focusFirst: false });
    const first = $(".tab-manager-open", dom.tabManagerList);
    if (first) first.focus({ preventScroll: true });
    else if (!dom.tabReopenBtn.disabled) dom.tabReopenBtn.focus({ preventScroll: true });
  }

  function renderBacklinks() {
    const links = activeNote().backlinks || [];
    dom.backlinkCount.textContent = String(links.length);
    dom.backlinksCaption.textContent = links.length ? `有 ${links.length} 篇笔记提到了这里` : "还没有笔记提到这里";
    dom.backlinksList.innerHTML = links
      .map(
        (item) =>
          `<button class="backlink" type="button" data-backlink-source="${escapeHtml(item.source)}" aria-label="打开来源笔记：${escapeHtml(item.source)}">` +
          `<div class="backlink-top"><span class="backlink-source">${escapeHtml(item.source)}</span><span class="backlink-type">${escapeHtml(item.type)}</span></div>` +
          `<p class="backlink-quote">${escapeHtml(item.quote)}</p>` +
          `<p class="backlink-context">${escapeHtml(item.context)}</p>` +
          `</button>`
      )
      .join("");
  }

  function renderNoteMeta() {
    const note = activeNote();
    const verified = note.verified;
    dom.tagText.textContent = note.tag;
    dom.updatedMeta.textContent = note.updated;
    dom.verifyBy.textContent = verified ? verified.by : "尚未核实";
    dom.verifyTime.textContent = verified ? verified.time : "—";
    dom.verifyReview.textContent = verified ? verified.reviewDate || "未安排" : "—";
    dom.verifyBasis.textContent = verified ? verified.basis : "尚未填写核实依据。";
    renderBacklinks();
  }

  function showEmptyWorkspace() {
    if (!isBlankTab(state.activeTabId) || !state.tabs.includes(state.activeTabId)) {
      const existing = state.tabs.find(isBlankTab);
      state.activeTabId = existing || nextBlankTabId();
      if (!state.tabs.includes(state.activeTabId)) state.tabs.push(state.activeTabId);
    }
    state.activeHeading = "";
    state.mode = "edit";
    state.contextOpen = true;
    state.lastEditorTabId = state.activeTabId;
    closeAllPopovers();
    enterEditorView();
    dom.paper.classList.add("is-empty");
    dom.paper.dataset.mode = "edit";
    dom.emptyPage.hidden = false;
    dom.titleEl.setAttribute("contenteditable", "false");
    syncChromeForMode();
    renderTabs();
    syncTreeSelection();
    updateViewHash();
  }

  function updateNavSelection() {
    $$(".nav-item").forEach((item) => {
      const view = item.dataset.view;
      const active = state.modal ? view === state.modal : view === state.view;
      item.classList.toggle("is-active", active);
      if (active && !MODAL_NAMES.includes(view)) item.setAttribute("aria-current", "page");
      else item.removeAttribute("aria-current");
      if (MODAL_NAMES.includes(view)) item.setAttribute("aria-expanded", String(state.modal === view));
    });
  }

  function openAppModal(name, { returnFocus = null } = {}) {
    if (!MODAL_NAMES.includes(name)) return;
    if (state.searchOpen) closeSearch({ restoreFocus: false });
    closeAllPopovers();
    if (!["verify", "info"].includes(name) && dom.app.classList.contains("library-hidden")) {
      setLibraryVisible(true);
    }
    const previousModal = state.modal;
    if (previousModal && previousModal !== name) {
      const previous = $(`#${previousModal}Modal`);
      if (previous) previous.hidden = true;
    }
    const active = document.activeElement;
    const activeInModal = active instanceof Element && Boolean(active.closest(".app-modal-backdrop"));
    if (!previousModal) {
      state.modalReturnFocus = returnFocus || (active instanceof HTMLElement && !activeInModal ? active : null);
    } else if (returnFocus) {
      state.modalReturnFocus = returnFocus;
    }
    state.modal = name;
    for (const modalName of MODAL_NAMES) {
      const modal = $(`#${modalName}Modal`);
      if (modal) modal.hidden = modalName !== name;
    }
    dom.app.classList.add("modal-open");
    updateNavSelection();
    if (name === "notifications") renderNotifications();
    else if (name === "settings") renderSettings();
    else if (name === "info") resetInfoForm();
    else if (name === "verify") resetVerifyForm();
    requestAnimationFrame(() => {
      const dialog = $(`#${name}Modal .app-modal`);
      if (name === "verify") dom.verifyBasisInput.focus({ preventScroll: true });
      else if (name === "info" && dom.infoSummary) dom.infoSummary.focus({ preventScroll: true });
      else if (dialog) dialog.focus({ preventScroll: true });
    });
  }

  function closeAppModals({ restoreFocus = true } = {}) {
    const name = state.modal;
    if (!name) return;
    const modal = $(`#${name}Modal`);
    if (modal) modal.hidden = true;
    state.modal = null;
    dom.app.classList.remove("modal-open");
    updateNavSelection();
    const previous = state.modalReturnFocus;
    state.modalReturnFocus = null;
    if (!restoreFocus) return;
    const navTrigger = $(`.nav-item[data-view="${name}"]`);
    const target =
      previous &&
      document.contains(previous) &&
      previous.offsetParent !== null &&
      !(previous instanceof Element && previous.closest(".app-modal-backdrop"))
        ? previous
        : navTrigger;
    requestAnimationFrame(() => {
      if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
    });
  }

  function toggleAppModal(name) {
    if (state.modal === name) closeAppModals();
    else openAppModal(name);
  }

  function updateViewHash() {
    const hash = state.view === "editor" ? "" : `#${state.view}`;
    if (location.hash === hash) return;
    try {
      history.replaceState(null, "", `${location.pathname}${location.search}${hash}`);
    } catch (_error) {
      // Some static previews disallow history updates; the in-memory view still works.
    }
  }

  function applyViewChrome() {
    const isPage = state.view !== "editor";
    dom.app.dataset.view = state.view;
    dom.paper.classList.toggle("is-page", isPage);
    for (const name of PAGE_NAMES) {
      const page = $(`#${name}Page`);
      if (page) page.hidden = state.view !== name;
    }
    dom.emptyPage.hidden = isPage || Boolean(activeNote());
    updateNavSelection();
    syncChromeForMode();
  }

  function enterEditorView() {
    state.view = "editor";
    applyViewChrome();
  }

  function showGraphWorkspace({ updateHash = true, focusTab = false } = {}) {
    state.view = "graph";
    state.activeHeading = "";
    applyViewChrome();
    renderTabs();
    syncTreeSelection();
    renderGraph();
    if (updateHash) updateViewHash();
    requestAnimationFrame(() => {
      revealActiveTab();
      if (focusTab) {
        const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
        if (activeTab) activeTab.focus({ preventScroll: true });
      }
    });
  }

  function openGraphTab({ updateHash = true, focusTab = false } = {}) {
    if (state.searchOpen) closeSearch({ restoreFocus: false });
    closeAllPopovers();
    if (state.activeTabId !== GRAPH_TAB_ID) {
      flushAutoSave();
      syncFromDOM();
      const activeIndex = state.tabs.indexOf(state.activeTabId);
      const replacingBlank = isBlankTab(state.activeTabId) && activeIndex >= 0;
      if (!state.tabs.includes(GRAPH_TAB_ID)) {
        if (replacingBlank) state.tabs.splice(activeIndex, 1, GRAPH_TAB_ID);
        else state.tabs.push(GRAPH_TAB_ID);
      } else if (replacingBlank) {
        state.tabs.splice(activeIndex, 1);
      }
      state.activeTabId = GRAPH_TAB_ID;
      state.activeHeading = "";
    } else if (state.view === "graph") {
      if (updateHash) updateViewHash();
      return;
    }
    showGraphWorkspace({ updateHash, focusTab });
  }

  function setView(view, { updateHash = true } = {}) {
    if (view === "graph") {
      openGraphTab({ updateHash });
      return;
    }
    if (view !== "editor") return;
    if (state.searchOpen) closeSearch({ restoreFocus: false });
    closeAllPopovers();
    if (state.activeTabId === GRAPH_TAB_ID) {
      const lastEditorTab = state.lastEditorTabId;
      if (isBlankTab(lastEditorTab) && state.tabs.includes(lastEditorTab)) {
        activateBlankTab(lastEditorTab);
      } else if (state.notes[lastEditorTab] && state.tabs.includes(lastEditorTab)) {
        activateTab(lastEditorTab);
      } else {
        showEmptyWorkspace();
      }
      if (updateHash) updateViewHash();
      return;
    }
    if (activeNote()) renderEditor();
    else showEmptyWorkspace();
    if (updateHash) updateViewHash();
  }

  function renderEditor({ resetScroll = false } = {}) {
    const note = activeNote();
    dom.paper.classList.remove("is-empty");
    enterEditorView();
    state.lastEditorTabId = state.activeTabId;
    dom.titleEl.textContent = note.title;
    renderBlocks();
    dom.paper.dataset.mode = state.mode;
    renderNoteMeta();
    renderTabs();
    syncTreeSelection();

    setModeUI();
    setEditability();
    renderOutline();
    updateDirtyUI();
    syncChromeForMode();

    if (resetScroll) dom.docScroller.scrollTop = 0;
  }

  /* ─────────────────────────  Tabs  ───────────────────────── */

  function activateTab(id) {
    const focusWasInTabs = dom.tabViewport.contains(document.activeElement);
    if (isGraphTab(id)) {
      if (!state.tabs.includes(id)) return;
      openGraphTab({ focusTab: focusWasInTabs });
      return;
    }
    if (!state.notes[id] || state.activeTabId === id) return;
    state.activeTabId = id;
    state.activeHeading = "";
    dom.docScroller.scrollTop = 0;
    renderEditor();
    requestAnimationFrame(() => {
      updateActiveHeadingFromScroll();
      revealActiveTab();
      if (focusWasInTabs) {
        const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
        if (activeTab) activeTab.focus({ preventScroll: true });
      }
    });
  }

  function openNote(id) {
    if (!state.notes[id]) return;
    if (state.activeTabId === id) {
      if (state.view !== "editor") {
        enterEditorView();
        updateViewHash();
      }
      return;
    }
    flushAutoSave();
    syncFromDOM();
    closeAllPopovers();
    const activeIndex = state.tabs.indexOf(state.activeTabId);
    const replacingBlank = isBlankTab(state.activeTabId) && activeIndex >= 0;
    if (!state.tabs.includes(id)) {
      if (replacingBlank) state.tabs.splice(activeIndex, 1, id);
      else state.tabs.push(id);
    } else if (replacingBlank) {
      state.tabs.splice(activeIndex, 1);
    }
    activateTab(id);
    updateViewHash();
  }

  function ensureInboxGroup() {
    let group = $('.tree-group[data-folder="inbox"]', dom.noteTree);
    if (group) return group;
    group = document.createElement("div");
    group.className = "tree-group is-open";
    group.dataset.folder = "inbox";
    group.innerHTML = [
      '<button class="tree-row folder-row" type="button" role="treeitem" aria-expanded="true" aria-controls="folder-inbox">',
      '<span class="tree-swap" aria-hidden="true">',
      '<svg class="icon tree-folder tree-folder-closed"><use href="icons.svg#ic-tabler-folder-outline"></use></svg>',
      '<svg class="icon tree-folder tree-folder-open"><use href="icons.svg#ic-tabler-folder-open-outline"></use></svg>',
      '<svg class="icon tree-chevron" viewBox="0 0 24 24"><path d="M8 5.5 18 12 8 18.5Z" fill="currentColor"></path></svg>',
      "</span>",
      '<span class="tree-label">草稿</span>',
      "</button>",
      '<div class="tree-children" id="folder-inbox" role="group"></div>',
    ].join("");
    dom.noteTree.appendChild(group);
    return group;
  }

  function createNewNote() {
    closeAllPopovers();
    flushAutoSave();
    syncFromDOM();
    if (state.noteFilter !== "all") setNoteFilter("all");
    const inbox = ensureInboxGroup();
    const children = $(".tree-children", inbox);
    let seq = 1;
    while (state.notes[`new-${seq}`]) seq += 1;
    const id = `new-${seq}`;
    const title = "未命名笔记";
    const blocks = [P("p-1", "")];
    state.notes[id] = {
      id,
      title,
      tag: "草稿",
      updated: "刚刚更新",
      verified: null,
      reviewRequired: false,
      backlinks: [],
      blocks,
      meta: {
        summary: "",
        kind: "knowledge",
        status: "active",
        tags: ["草稿"],
        appliesTo: [],
        sources: [],
        reviewAfter: "",
        expiresAt: "",
        supersededBy: "",
      },
      saved: { title, blocks: clone(blocks), markdown: blocksToMarkdown(blocks), trusted: false },
    };

    const row = document.createElement("button");
    row.type = "button";
    row.className = "tree-row note-row";
    row.setAttribute("role", "treeitem");
    row.dataset.note = id;
    row.title = title;
    const label = document.createElement("span");
    label.className = "note-title";
    label.textContent = title;
    row.appendChild(label);
    children.appendChild(row);

    inbox.classList.add("is-open");
    children.hidden = false;
    const folder = $(".folder-row", inbox);
    if (folder) folder.setAttribute("aria-expanded", "true");

    const blankIndex = isBlankTab(state.activeTabId) ? state.tabs.indexOf(state.activeTabId) : -1;
    if (blankIndex >= 0) state.tabs.splice(blankIndex, 1, id);
    else state.tabs.push(id);
    state.mode = "edit";
    activateTab(id);
    updateViewHash();
    requestAnimationFrame(() => {
      revealActiveTab();
      row.scrollIntoView({ block: "nearest" });
      dom.titleEl.focus({ preventScroll: true });
      const range = document.createRange();
      range.selectNodeContents(dom.titleEl);
      const selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
    });
    showToast("已新建笔记");
  }

  function openBlankTab() {
    closeAllPopovers();
    flushAutoSave();
    syncFromDOM();
    const id = nextBlankTabId();
    state.tabs.push(id);
    state.activeTabId = id;
    showEmptyWorkspace();
    requestAnimationFrame(() => {
      revealActiveTab();
      const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
      if (activeTab) activeTab.focus({ preventScroll: true });
    });
  }

  function activateBlankTab(id) {
    if (!isBlankTab(id) || !state.tabs.includes(id)) return;
    if (state.activeTabId === id) {
      if (state.view !== "editor") {
        enterEditorView();
        updateViewHash();
      }
      return;
    }
    flushAutoSave();
    syncFromDOM();
    closeAllPopovers();
    state.activeTabId = id;
    state.activeHeading = "";
    dom.docScroller.scrollTop = 0;
    showEmptyWorkspace();
    requestAnimationFrame(() => {
      const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
      if (activeTab) activeTab.focus({ preventScroll: true });
    });
  }

  function activateNoteTab(id) {
    if (!state.notes[id]) return;
    if (!state.tabs.includes(id)) {
      openNote(id);
      return;
    }
    if (state.activeTabId === id) {
      if (state.view !== "editor") {
        enterEditorView();
        updateViewHash();
      }
      return;
    }
    flushAutoSave();
    syncFromDOM();
    closeAllPopovers();
    activateTab(id);
    updateViewHash();
  }

  function requestCloseTabs(ids, { title, description, returnFocus } = {}) {
    const targets = state.tabs.filter((id) => ids.includes(id));
    if (!targets.length) return;
    flushAutoSave();
    syncFromDOM();
    const dirtyIds = targets.filter((id) => Boolean(state.notes[id]) && !isBlankTab(id) && isNoteDirty(state.notes[id]));
    const onlyBlankTabs = targets.length === state.tabs.length && targets.every(isBlankTab);
    const finish = () => {
      closeTabsNow(targets, { discardIds: dirtyIds });
      showToast(
        onlyBlankTabs
          ? "已关闭空标签页，并打开了一个新的空标签页"
          : targets.length === 1
            ? "已关闭标签页"
            : `已关闭 ${targets.length} 个标签页`
      );
    };
    if (dirtyIds.length) {
      const single = targets.length === 1;
      openDialog({
        title: title || "关闭未保存的笔记？",
        description:
          description ||
          (single
            ? `《${state.notes[targets[0]].title.trim() || "未命名笔记"}》有尚未保存的修改，关闭后会丢失。`
            : `其中有 ${dirtyIds.length} 个标签页包含尚未保存的修改，关闭后会丢失。`),
        confirmLabel: "关闭",
        returnFocus,
        onConfirm: finish,
      });
      return;
    }
    finish();
  }

  function requestCloseTab(id, options = {}) {
    requestCloseTabs([id], options);
  }

  function closeTabsNow(ids, { discardIds = [] } = {}) {
    const closing = state.tabs.filter((id) => ids.includes(id));
    if (!closing.length) return;
    const activeIndexBefore = state.tabs.indexOf(state.activeTabId);
    const activeRemoved = closing.includes(state.activeTabId);
    const focusIndex = state.tabs.indexOf(closing[0]);
    for (const id of closing) {
      if (isBlankTab(id)) continue;
      const index = state.tabs.indexOf(id);
      state.closedTabs.push({ id, index });
      if (isGraphTab(id)) continue;
      if (discardIds.includes(id) && state.notes[id]) {
        const note = state.notes[id];
        note.title = note.saved.title;
        note.blocks = clone(note.saved.blocks);
        updateNoteTreeTitle(note);
      }
    }
    if (state.closedTabs.length > 20) state.closedTabs = state.closedTabs.slice(-20);
    state.tabs = state.tabs.filter((id) => !closing.includes(id));
    if (!state.tabs.length) {
      state.activeTabId = nextBlankTabId();
      state.tabs.push(state.activeTabId);
      state.activeHeading = "";
      dom.docScroller.scrollTop = 0;
      showEmptyWorkspace();
    } else if (activeRemoved) {
      state.activeTabId = state.tabs[Math.min(activeIndexBefore, state.tabs.length - 1)];
      state.activeHeading = "";
      dom.docScroller.scrollTop = 0;
      if (isGraphTab(state.activeTabId)) showGraphWorkspace({ updateHash: true });
      else if (isBlankTab(state.activeTabId)) showEmptyWorkspace();
      else {
        renderEditor();
        updateViewHash();
      }
    } else {
      renderTabs();
    }
    if (!dom.tabManagerPop.hidden) renderTabManager();
    requestAnimationFrame(() => {
      if (!dom.tabManagerPop.hidden) {
        const rows = $$(".tab-manager-open", dom.tabManagerList);
        if (rows.length) rows[Math.min(focusIndex, rows.length - 1)].focus({ preventScroll: true });
        else if (!dom.tabReopenBtn.disabled) dom.tabReopenBtn.focus({ preventScroll: true });
      } else {
        const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
        if (activeTab) activeTab.focus({ preventScroll: true });
        else {
          const firstAction = $(".empty-action", dom.emptyPage);
          if (firstAction) firstAction.focus({ preventScroll: true });
        }
      }
    });
  }

  function reopenClosedTab() {
    closeAllPopovers();
    flushAutoSave();
    syncFromDOM();
    let entry = null;
    while (state.closedTabs.length) {
      const next = state.closedTabs.pop();
      if ((isGraphTab(next.id) || state.notes[next.id]) && !state.tabs.includes(next.id)) {
        entry = next;
        break;
      }
    }
    if (!entry) {
      showToast("没有可重新打开的标签页");
      return;
    }
    const activeIndex = state.tabs.indexOf(state.activeTabId);
    if (isBlankTab(state.activeTabId) && activeIndex >= 0) {
      state.tabs.splice(activeIndex, 1, entry.id);
    } else {
      const index = Math.max(0, Math.min(entry.index, state.tabs.length));
      state.tabs.splice(index, 0, entry.id);
    }
    activateTab(entry.id);
    updateViewHash();
    window.requestAnimationFrame(() => {
      const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
      if (activeTab) activeTab.focus({ preventScroll: true });
    });
    showToast(
      isGraphTab(entry.id)
        ? "已重新打开「链接图谱」"
        : `已重新打开《${state.notes[entry.id].title.trim() || "未命名笔记"}》`
    );
  }

  function contextMenuItem(action, label, { disabled = false, tabId = "" } = {}) {
    return `<button class="menu-item" type="button" role="menuitem" data-tab-action="${action}" data-context-tab="${escapeHtml(tabId)}"${disabled ? " disabled" : ""}>${label}</button>`;
  }

  function openTabContextMenu(tabId, clientX, clientY) {
    closeAllPopovers();
    const tabEl = tabId ? $(`.doc-tab[data-tab-id="${CSS.escape(tabId)}"]`, dom.tabViewport) : null;
    const index = tabId ? state.tabs.indexOf(tabId) : -1;
    const onTab = index >= 0;
    const items = [];
    if (onTab) {
      items.push(contextMenuItem("close-tab", "关闭标签页", { tabId }));
      items.push(contextMenuItem("close-others", "关闭其它标签页", { tabId, disabled: state.tabs.length <= 1 }));
      items.push(contextMenuItem("close-right", "关闭右侧标签页", { tabId, disabled: index >= state.tabs.length - 1 }));
      items.push('<span class="menu-separator" role="separator"></span>');
    }
    items.push(contextMenuItem("new-tab", "新建笔记"));
    items.push(contextMenuItem("reopen-tab", "重新打开已关闭的标签页", { disabled: state.closedTabs.length === 0 }));
    dom.tabContextMenu.innerHTML = items.join("");
    dom.tabContextMenu.style.left = "0px";
    dom.tabContextMenu.style.top = "0px";
    openPopover(dom.tabContextMenu, null);
    state.tabContextTrigger = tabEl ? $(".doc-tab-select", tabEl) : ($(".doc-tab.is-active .doc-tab-select", dom.tabViewport) || dom.tabManagerBtn);
    const rect = dom.tabContextMenu.getBoundingClientRect();
    dom.tabContextMenu.style.left = `${Math.round(Math.max(8, Math.min(clientX, window.innerWidth - rect.width - 8)))}px`;
    dom.tabContextMenu.style.top = `${Math.round(Math.max(8, Math.min(clientY, window.innerHeight - rect.height - 8)))}px`;
  }

  function clearTabDrag() {
    if (state.tabDrag?.tabEl) {
      state.tabDrag.tabEl.classList.remove("is-dragging");
      state.tabDrag.tabEl.style.transform = "";
    }
    dom.tabDropLine.hidden = true;
    dom.app.classList.remove("is-tab-dragging");
    state.tabDrag = null;
  }

  function beginTabDrag(event) {
    if (event.button !== 0 || !event.isPrimary) return;
    const select = event.target instanceof Element ? event.target.closest(".doc-tab-select") : null;
    const tabEl = select ? select.closest(".doc-tab") : null;
    if (!tabEl) return;
    state.tabDrag = {
      id: tabEl.dataset.tabId,
      tabEl,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      active: false,
      newOrder: null,
      changed: false,
    };
  }

  function moveTabDrag(event) {
    const drag = state.tabDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < 5) return;
      drag.active = true;
      drag.tabEl.classList.add("is-dragging");
      dom.app.classList.add("is-tab-dragging");
      try {
        drag.tabEl.setPointerCapture(event.pointerId);
      } catch (_error) {
        // Synthetic pointer events may not support capture; window listeners still track the drag.
      }
    }
    event.preventDefault();
    drag.tabEl.style.transform = `translateX(${event.clientX - drag.startX}px)`;

    const candidates = $$(".doc-tab", dom.tabViewport).filter((el) => el !== drag.tabEl);
    let insertIndex = candidates.length;
    let before = null;
    for (let i = 0; i < candidates.length; i += 1) {
      const rect = candidates[i].getBoundingClientRect();
      if (event.clientX < rect.left + rect.width / 2) {
        insertIndex = i;
        before = candidates[i];
        break;
      }
    }
    const base = state.tabs.filter((id) => id !== drag.id);
    const next = base.slice();
    next.splice(insertIndex, 0, drag.id);
    drag.newOrder = next;
    drag.changed = next.join("|") !== state.tabs.join("|");

    const viewportRect = dom.tabViewport.getBoundingClientRect();
    const wrapperRect = dom.docTabs.getBoundingClientRect();
    let boundaryContentX;
    if (before) {
      boundaryContentX = before.getBoundingClientRect().left - viewportRect.left + dom.tabViewport.scrollLeft - 1;
    } else if (candidates.length) {
      boundaryContentX = candidates[candidates.length - 1].getBoundingClientRect().right - viewportRect.left + dom.tabViewport.scrollLeft + 1;
    } else {
      boundaryContentX = dom.tabViewport.clientWidth - 1;
    }
    dom.tabDropLine.hidden = !drag.changed;
    dom.tabDropLine.style.left = `${viewportRect.left - wrapperRect.left + boundaryContentX}px`;
  }

  function finishTabDrag(event, { cancelled = false } = {}) {
    const drag = state.tabDrag;
    if (!drag || (event && event.pointerId !== undefined && event.pointerId !== drag.pointerId)) return;
    const wasActive = drag.active;
    const changed = drag.changed;
    const order = drag.newOrder;
    const id = drag.id;
    clearTabDrag();
    if (!wasActive) return;
    state.suppressTabClick = true;
    window.setTimeout(() => {
      state.suppressTabClick = false;
    }, 0);
    if (cancelled || !changed || !order) return;
    closeAllPopovers();
    state.tabs = order;
    renderTabs();
    requestAnimationFrame(() => {
      revealActiveTab();
      const select = $(`.doc-tab[data-tab-id="${CSS.escape(id)}"] .doc-tab-select`, dom.tabViewport);
      if (select) select.focus({ preventScroll: true });
    });
  }

  /* ─────────────────────────  Modes  ───────────────────────── */

  function switchMode(nextMode) {
    if (!activeNote() || nextMode === state.mode) return;
    closeAllPopovers();
    flushAutoSave();
    syncFromDOM();
    state.mode = nextMode === "read" ? "read" : "edit";
    if (state.mode === "read") state.contextOpen = true;
    dom.paper.dataset.mode = state.mode;
    setModeUI();
    setEditability();
    updateDirtyUI();
    syncChromeForMode();
    if (state.mode === "read") requestAnimationFrame(updateActiveHeadingFromScroll);
  }

  function placeCaretAtEnd(element) {
    const range = document.createRange();
    range.selectNodeContents(element);
    range.collapse(false);
    const selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
  }

  /* ─────────────────────────  Saving + restoring  ───────────────────────── */

  function clearAutoSaveTimer() {
    if (state.autoSaveTimer === null) return;
    window.clearTimeout(state.autoSaveTimer);
    state.autoSaveTimer = null;
  }

  function scheduleAutoSave() {
    clearAutoSaveTimer();
    const note = activeNote();
    if (!note) return;
    const id = note.id;
    state.autoSaveTimer = window.setTimeout(() => {
      state.autoSaveTimer = null;
      if (state.activeTabId === id) saveNote({ auto: true });
    }, AUTOSAVE_DELAY);
  }

  function flushAutoSave() {
    if (state.autoSaveTimer === null) return false;
    clearAutoSaveTimer();
    return saveNote({ auto: true });
  }

  function saveNote({ auto = false } = {}) {
    clearAutoSaveTimer();
    syncFromDOM();
    const note = activeNote();
    if (!note) {
      if (!auto) showToast("先新建或打开一篇笔记");
      return false;
    }

    if (!isDirty()) {
      if (!auto) showToast("已经是最新保存");
      return false;
    }

    const cleanTitle = note.title.replace(/\s+/g, " ").trim();
    if (!cleanTitle) {
      if (!auto) {
        showToast("先写一个标题，再保存");
        if (state.mode !== "edit") switchMode("edit");
        dom.titleEl.focus({ preventScroll: false });
        placeCaretAtEnd(dom.titleEl);
      }
      return false;
    }

    const newMarkdown = blocksToMarkdown(note.blocks);
    const remainsTrusted = note.saved.trusted === true && newMarkdown === note.saved.markdown;
    note.title = cleanTitle;
    // Auto-save must not rewrite the title while it is being typed in (that would reset the caret).
    if (!auto || document.activeElement !== dom.titleEl) dom.titleEl.textContent = cleanTitle;
    note.saved = {
      title: cleanTitle,
      blocks: clone(note.blocks),
      markdown: newMarkdown,
      trusted: remainsTrusted,
    };

    updateNoteTreeTitle(note);
    const previousFeedback = state.savingIds.get(note.id);
    if (previousFeedback !== undefined) window.clearTimeout(previousFeedback);
    const feedbackTimer = window.setTimeout(() => {
      if (state.savingIds.get(note.id) !== feedbackTimer) return;
      state.savingIds.delete(note.id);
      updateDirtyUI();
      if (!auto && state.activeTabId === note.id) showToast("已保存到本地");
    }, SAVE_FEEDBACK_DELAY);
    state.savingIds.set(note.id, feedbackTimer);
    updateDirtyUI();
    return true;
  }

  function restoreSaved() {
    const note = activeNote();
    clearAutoSaveTimer();
    const pendingFeedback = state.savingIds.get(note.id);
    if (pendingFeedback !== undefined) {
      window.clearTimeout(pendingFeedback);
      state.savingIds.delete(note.id);
    }
    note.title = note.saved.title;
    note.blocks = clone(note.saved.blocks);
    state.activeHeading = "";
    updateNoteTreeTitle(note);
    renderEditor({ resetScroll: true });
    requestAnimationFrame(updateActiveHeadingFromScroll);
    showToast("已还原到上次保存");
  }

  function openDialog({ title, description, confirmLabel, onConfirm, returnFocus = null }) {
    const active = document.activeElement;
    closeAllPopovers();
    state.pendingDialogAction = onConfirm;
    state.previousFocus =
      returnFocus ||
      (active && active !== document.body && document.contains(active) && active.offsetParent !== null ? active : dom.moreBtn);
    dom.dialogTitle.textContent = title;
    dom.dialogDesc.textContent = description;
    dom.dialogConfirm.textContent = confirmLabel;
    dom.confirmDialog.hidden = false;
    dom.dialogCancel.focus({ preventScroll: true });
  }

  function closeDialog({ restoreFocus = true } = {}) {
    if (dom.confirmDialog.hidden) return;
    dom.confirmDialog.hidden = true;
    state.pendingDialogAction = null;
    if (restoreFocus) {
      const target = state.previousFocus && document.contains(state.previousFocus) ? state.previousFocus : dom.moreBtn;
      if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
    }
  }

  function confirmDialogAction() {
    const action = state.pendingDialogAction;
    dom.confirmDialog.hidden = true;
    state.pendingDialogAction = null;
    if (typeof action === "function") action();
    const target = state.previousFocus && document.contains(state.previousFocus) ? state.previousFocus : dom.moreBtn;
    if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
  }

  /* ─────────────────────────  Popovers + toast  ───────────────────────── */

  const popoverPairs = [
    { pop: dom.workspaceFilterPop, trigger: dom.workspaceFilterBtn },
    { pop: dom.verifyPop, trigger: dom.verifyBtn },
    { pop: dom.moreMenu, trigger: dom.moreBtn },
    { pop: dom.aiPop, trigger: dom.aiAccessBtn },
    { pop: dom.tabManagerPop, trigger: dom.tabManagerBtn },
    { pop: dom.tabContextMenu, trigger: null },
  ];

  let workspaceReviewCloseTimer = 0;

  function cancelWorkspaceReviewClose() {
    if (!workspaceReviewCloseTimer) return;
    window.clearTimeout(workspaceReviewCloseTimer);
    workspaceReviewCloseTimer = 0;
  }

  function closeWorkspaceReviewSubmenu({ restoreFocus = false } = {}) {
    cancelWorkspaceReviewClose();
    if (!dom.workspaceReviewPop) return;
    dom.workspaceReviewPop.hidden = true;
    if (dom.workspaceReviewOption) {
      dom.workspaceReviewOption.setAttribute("aria-expanded", "false");
      if (restoreFocus) dom.workspaceReviewOption.focus({ preventScroll: true });
    }
  }

  function positionWorkspaceReviewSubmenu() {
    if (!dom.workspaceReviewPop || dom.workspaceReviewPop.hidden || !dom.workspaceFilterPop) return;
    const main = dom.workspaceFilterPop;
    const mainRect = main.getBoundingClientRect();
    const optionRect = dom.workspaceReviewOption
      ? dom.workspaceReviewOption.getBoundingClientRect()
      : mainRect;
    const submenu = dom.workspaceReviewPop;
    const gap = 6;
    const width = submenu.offsetWidth || 186;
    const height = submenu.offsetHeight || 185;
    let left = main.offsetWidth + gap;
    if (mainRect.left + left + width > window.innerWidth - 8) left = -width - gap;
    let top = optionRect.top - mainRect.top;
    if (mainRect.top + top + height > window.innerHeight - 8) {
      top = Math.max(8 - mainRect.top, window.innerHeight - 8 - height - mainRect.top);
    }
    submenu.style.left = `${Math.round(left)}px`;
    submenu.style.top = `${Math.round(top)}px`;
  }

  function openWorkspaceReviewSubmenu({ focusItem = false } = {}) {
    if (
      !dom.workspaceFilterPop ||
      dom.workspaceFilterPop.hidden ||
      !dom.workspaceReviewPop ||
      !dom.workspaceReviewOption
    ) {
      return;
    }
    cancelWorkspaceReviewClose();
    dom.workspaceReviewPop.hidden = false;
    dom.workspaceReviewOption.setAttribute("aria-expanded", "true");
    positionWorkspaceReviewSubmenu();
    if (focusItem) {
      const selected =
        $("[data-note-filter-option][aria-checked='true']", dom.workspaceReviewPop) ||
        $("[data-note-filter-option]", dom.workspaceReviewPop);
      if (selected) selected.focus({ preventScroll: true });
    }
  }

  function scheduleWorkspaceReviewClose() {
    cancelWorkspaceReviewClose();
    workspaceReviewCloseTimer = window.setTimeout(() => {
      workspaceReviewCloseTimer = 0;
      if (!dom.workspaceReviewPop || dom.workspaceReviewPop.hidden) return;
      const active = document.activeElement;
      if (
        (dom.workspaceReviewOption && active === dom.workspaceReviewOption) ||
        dom.workspaceReviewPop.contains(active)
      ) {
        return;
      }
      closeWorkspaceReviewSubmenu();
    }, 180);
  }

  function closeAllPopovers({ restoreFocus = false } = {}) {
    closeWorkspaceReviewSubmenu();
    let focusTarget = null;
    for (const { pop, trigger } of popoverPairs) {
      if (pop.hidden) continue;
      const returnTarget = pop === dom.tabContextMenu ? state.tabContextTrigger : trigger;
      if (restoreFocus && pop.contains(document.activeElement) && returnTarget && document.contains(returnTarget)) focusTarget = returnTarget;
      pop.hidden = true;
      if (pop === dom.tabContextMenu) state.tabContextTrigger = null;
      if (trigger) trigger.setAttribute("aria-expanded", "false");
    }
    if (focusTarget && typeof focusTarget.focus === "function") focusTarget.focus({ preventScroll: true });
  }

  function openPopover(pop, trigger, { focusFirst = true } = {}) {
    closeAllPopovers();
    pop.hidden = false;
    if (trigger) trigger.setAttribute("aria-expanded", "true");
    if (focusFirst) {
      const first = pop.querySelector("button:not([disabled])");
      if (first) first.focus({ preventScroll: true });
    }
  }

  function togglePopover(pop, trigger, options = {}) {
    const wasOpen = !pop.hidden;
    closeAllPopovers({ restoreFocus: wasOpen });
    if (wasOpen) return;
    openPopover(pop, trigger, options);
  }

  function triggerForPopover(pop) {
    const pair = popoverPairs.find((entry) => entry.pop === pop);
    return pair ? pair.trigger : null;
  }

  function showToast(message) {
    dom.toast.textContent = message;
    dom.toast.classList.add("is-visible");
    window.clearTimeout(state.toastTimer);
    state.toastTimer = window.setTimeout(() => {
      dom.toast.classList.remove("is-visible");
    }, 2600);
  }

  /* ─────────────────────────  Copy + export  ───────────────────────── */

  function currentMarkdown() {
    syncFromDOM();
    return blocksToMarkdown(activeNote().blocks);
  }

  function fallbackCopy(text) {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    area.style.top = "0";
    document.body.appendChild(area);
    area.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (_error) {
      ok = false;
    }
    area.remove();
    return ok;
  }

  async function copyMarkdown() {
    const text = currentMarkdown();
    try {
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        await navigator.clipboard.writeText(text);
        showToast("已复制 Markdown");
        return;
      }
    } catch (_error) {
      // Fall through to the selection-based copy path.
    }
    if (fallbackCopy(text)) showToast("已复制 Markdown");
    else showToast("复制没有成功，请稍后再试");
  }

  function exportSafeHtml(blocks) {
    return blocks
      .map((block) => {
        switch (block.type) {
          case "heading":
            return `<h2>${escapeHtml(block.text)}</h2>`;
          case "tasks":
            return (
              `<ul class="tasks">` +
              block.items
                .map((item) => `<li class="${item.done ? "is-done" : ""}"><span class="mark" aria-hidden="true">${item.done ? "✓" : ""}</span><span>${item.html}</span></li>`)
                .join("") +
              `</ul>`
            );
          case "quote":
            return `<blockquote>${block.html}</blockquote>`;
          default:
            return `<p class="${block.type === "lead" ? "lead" : ""}">${block.html}</p>`;
        }
      })
      .join("\n");
  }

  function exportHtml() {
    closeAllPopovers();
    syncFromDOM();
    const note = activeNote();
    const blocks = note.blocks;
    const title = note.title.trim() || "未命名笔记";
    const article = exportSafeHtml(blocks);
    const trustState = trustStateFor(note);
    const trustLabel = trustState === "trusted" ? "可信 · 已核实" : trustState === "review" ? "已核实 · 待重新评审" : "未核实";
    const html = [
      "<!doctype html>",
      '<html lang="zh-CN">',
      "<head>",
      '<meta charset="utf-8">',
      `<meta name="viewport" content="width=device-width, initial-scale=1">`,
      `<title>${escapeHtml(title)}</title>`,
      "<style>",
      ":root{color-scheme:dark}",
      "body{margin:0;background:#0b0b0b;color:#d5d5d5;font:14px/1.82 'Segoe UI','Microsoft YaHei UI',sans-serif}",
      "main{max-width:680px;margin:0 auto;padding:48px 28px 64px}",
      "h1{font:650 26px/1.35 'Noto Serif SC','Songti SC',serif;color:#f5f5f5;margin:0 0 14px;letter-spacing:.01em}",
      "h2{font:650 17px/1.5 'Noto Serif SC','Songti SC',serif;color:#eaeaea;margin:20px 0 6px;letter-spacing:.01em}",
      "p{margin:0 0 8px;white-space:pre-wrap}.lead{font-weight:400}",
      "strong{color:#f6f6f6}.wikilink{color:#f5f5f5;text-decoration:underline;text-underline-offset:3px}",
      ".inline-code{font-family:Consolas,monospace;font-size:13px;padding:1px 5px;border-radius:4px;background:#2c2c2c;color:#ebebeb}",
      ".tasks{list-style:none;margin:4px 0 12px;padding:0}.tasks li{display:flex;gap:8px;padding:2px 0;align-items:flex-start}",
      ".mark{display:inline-grid;place-items:center;flex:none;width:22px;height:22px;margin-top:1px;border-radius:6px;background:#2f2f2f;color:#111;font-weight:700}",
      ".is-done .mark{background:#eeeeee}.is-done span:last-child{color:#949494;text-decoration:line-through}",
      "blockquote{margin:14px 0;padding:12px 16px;border-radius:8px;background:#222;color:#d6d6d6;font:400 14px/1.8 'Segoe UI','Microsoft YaHei UI',sans-serif}",
      ".note{color:#8c8c8c;font-size:11px;letter-spacing:.03em;margin-bottom:20px}",
      "</style>",
      "</head>",
      "<body><main>",
      `<div class="note">由 note 导出 · ${trustLabel}</div>`,
      `<h1>${escapeHtml(title)}</h1>`,
      article,
      "</main></body></html>",
    ].join("\n");

    try {
      const blob = new Blob([html], { type: "text/html;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = `${title.replace(/[\\/:*?"<>|]/g, "-").replace(/\s+/g, " ").trim().slice(0, 60) || "note"}.html`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1200);
      showToast("已生成 HTML 下载");
    } catch (_error) {
      showToast("导出没有成功，请稍后再试");
    }
  }

  /* ─────────────────────────  Outline + scroll sync  ───────────────────────── */

  function headingRow(id) {
    return dom.blocks.querySelector(`.heading-row[data-id="${CSS.escape(id)}"]`);
  }

  function jumpToHeading(id) {
    const row = headingRow(id);
    if (!row) return;
    setActiveOutline(id);
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    row.scrollIntoView({ behavior: reduceMotion ? "auto" : "smooth", block: "start" });
  }

  function updateActiveHeadingFromScroll() {
    if (!activeNote()) return;
    if (state.mode !== "read" || state.activeTab !== "outline") return;
    const headings = activeNote().blocks.filter((block) => block.type === "heading");
    if (!headings.length) return;

    const scrollerTop = dom.docScroller.getBoundingClientRect().top;
    let active = headings[0].id;
    for (const heading of headings) {
      const row = headingRow(heading.id);
      if (!row) continue;
      if (row.getBoundingClientRect().top - scrollerTop <= 142) active = heading.id;
      else break;
    }
    const atBottom = dom.docScroller.scrollTop + dom.docScroller.clientHeight >= dom.docScroller.scrollHeight - 3;
    if (atBottom && dom.docScroller.scrollTop > 0) active = headings[headings.length - 1].id;
    if (active !== state.activeHeading) setActiveOutline(active);
  }

  function setContextTab(tab) {
    state.activeTab = tab === "links" ? "links" : "outline";
    $$(".context-tab").forEach((button) => {
      const active = button.dataset.tab === state.activeTab;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", active ? "true" : "false");
    });
    dom.outlinePanel.hidden = state.activeTab !== "outline";
    dom.linksPanel.hidden = state.activeTab !== "links";
    if (state.activeTab === "outline") {
      requestAnimationFrame(updateActiveHeadingFromScroll);
    }
  }

  /* ─────────────────────────  Rails  ───────────────────────── */

  function setLibraryWidth(width) {
    state.libraryWidth = Math.max(LIBRARY_WIDTH.min, Math.min(LIBRARY_WIDTH.max, Math.round(width)));
    dom.app.style.setProperty("--left-w", `${state.libraryWidth}px`);
    dom.libraryResizer.setAttribute("aria-valuenow", String(state.libraryWidth));
    positionWorkspaceFilterPop();
  }

  function setLibraryVisible(visible) {
    const active = document.activeElement;
    const focusWasInLibrary = dom.library.contains(active) || active === dom.libraryResizer;
    if (!visible) {
      if (state.searchOpen) closeSearch({ restoreFocus: false });
      closeAllPopovers();
      dom.app.classList.add("library-hidden");
      dom.library.inert = true;
      dom.library.setAttribute("aria-hidden", "true");
      if (focusWasInLibrary) dom.libraryToggle.focus({ preventScroll: true });
    } else {
      if (state.libraryWidth < LIBRARY_WIDTH.min) setLibraryWidth(LIBRARY_WIDTH.default);
      dom.app.classList.remove("library-hidden");
      dom.library.inert = false;
      dom.library.removeAttribute("aria-hidden");
    }
    dom.libraryToggle.setAttribute("aria-pressed", String(visible));
    dom.libraryToggle.setAttribute("aria-label", visible ? "收起书库" : "展开书库");
    dom.libraryToggle.title = `${visible ? "收起书库" : "展开书库"} (Ctrl + \\)`;
  }

  function toggleLibrary() {
    setLibraryVisible(dom.app.classList.contains("library-hidden"));
  }

  // Editing stays document-only. Reading reveals verification,
  // outline, backlinks and trust; the context rail can then be toggled by hand.
  function syncChromeForMode() {
    const reading = state.mode === "read" && state.view === "editor";
    const showContext = reading && state.contextOpen;
    dom.verifyBtn.hidden = !reading;
    dom.contextToggle.hidden = !reading;
    dom.app.classList.toggle("context-hidden", !showContext);
    dom.context.inert = !showContext;
    dom.context.setAttribute("aria-hidden", String(!showContext));
    dom.contextToggle.setAttribute("aria-pressed", String(showContext));
    dom.contextToggle.setAttribute("aria-label", showContext ? "隐藏脉络面板" : "显示脉络面板");
    dom.contextToggle.title = showContext ? "隐藏脉络面板" : "显示脉络面板";
  }

  function setContextVisible(visible) {
    if (state.mode !== "read") return;
    if (!visible && dom.context.contains(document.activeElement)) {
      dom.contextToggle.focus({ preventScroll: true });
    }
    state.contextOpen = Boolean(visible);
    syncChromeForMode();
    if (state.contextOpen) requestAnimationFrame(updateActiveHeadingFromScroll);
  }

  function noteSearchableText(note) {
    const parts = [];
    for (const block of note.blocks) {
      if (block.type === "heading") parts.push(block.text);
      else if (block.type === "tasks") {
        for (const item of block.items) parts.push(plainText(item.html || ""));
      } else parts.push(plainText(block.html || ""));
    }
    return parts.join(" ").replace(/\s+/g, " ").trim();
  }

  function highlightMatch(text, query) {
    if (!query) return escapeHtml(text);
    const lowerText = text.toLowerCase();
    const lowerQuery = query.toLowerCase();
    if (!lowerQuery) return escapeHtml(text);
    let result = "";
    let cursor = 0;
    let index = lowerText.indexOf(lowerQuery);
    while (index !== -1) {
      result += `${escapeHtml(text.slice(cursor, index))}<mark class="search-hit">${escapeHtml(text.slice(index, index + query.length))}</mark>`;
      cursor = index + query.length;
      index = lowerText.indexOf(lowerQuery, cursor);
    }
    return result + escapeHtml(text.slice(cursor));
  }

  function collectSearchEntries(query) {
    const q = query.toLowerCase();
    const entries = [];
    let order = 0;
    const today = localIsoDate();
    $$(".tree-group", dom.noteTree).forEach((group) => {
      const folder = ($(".folder-row .tree-label", group)?.textContent || "").trim();
      $$(".note-row", group).forEach((row) => {
        const id = row.dataset.note;
        const note = state.notes[id];
        if (!note) return;
        const meta = noteMetaFor(note);
        if (meta.status !== "active" || (meta.expiresAt && meta.expiresAt <= today)) return;
        const title = note.title.trim() || "未命名笔记";
        const tag = note.tag || "";
        const tagText = [tag, ...meta.tags, meta.summary].filter(Boolean).join(" ");
        const body = [meta.summary, noteSearchableText(note)].filter(Boolean).join(" ");
        const titleIndex = title.toLowerCase().indexOf(q);
        const bodyIndex = body.toLowerCase().indexOf(q);
        const folderIndex = folder.toLowerCase().indexOf(q);
        const tagIndex = tagText.toLowerCase().indexOf(q);
        if (q && titleIndex < 0 && bodyIndex < 0 && folderIndex < 0 && tagIndex < 0) return;
        const score = !q || titleIndex >= 0 ? 0 : tagIndex >= 0 || folderIndex >= 0 ? 1 : 2;
        entries.push({ id, title, tag, folder, body, bodyIndex, score, order: order++ });
      });
    });
    if (q) entries.sort((a, b) => a.score - b.score || a.order - b.order);
    return entries;
  }

  function makeSearchSnippet(entry, query) {
    if (!query || entry.bodyIndex < 0) return "";
    const max = 62;
    let start = Math.max(0, entry.bodyIndex - 22);
    let end = Math.min(entry.body.length, start + max);
    if (end - start < max) start = Math.max(0, end - max);
    const snippet = entry.body.slice(start, end).trim();
    return `${start > 0 ? "…" : ""}${snippet}${end < entry.body.length ? "…" : ""}`;
  }

  function syncSearchSelection(scroll = true) {
    const entries = state.searchEntries;
    const index = state.searchSelected;
    $$(".search-result", dom.searchResults).forEach((element, i) => {
      const selected = i === index;
      element.classList.toggle("is-selected", selected);
      element.setAttribute("aria-selected", String(selected));
    });
    const id = entries[index]?.id;
    if (!id) {
      dom.noteSearch.removeAttribute("aria-activedescendant");
      return;
    }
    dom.noteSearch.setAttribute("aria-activedescendant", `search-option-${id}`);
    if (scroll) {
      const active = $(`#search-option-${CSS.escape(id)}`, dom.searchResults);
      if (active) active.scrollIntoView({ block: "nearest" });
    }
  }

  function renderSearchResults({ selectId = null } = {}) {
    const query = dom.noteSearch.value.trim();
    const entries = collectSearchEntries(query);
    state.searchEntries = entries;
    dom.searchClear.hidden = !dom.noteSearch.value;
    if (!entries.length) {
      state.searchSelected = -1;
      dom.searchSummary.textContent = "没有找到匹配的笔记";
      dom.searchResults.innerHTML =
        '<div class="search-empty"><svg class="icon" aria-hidden="true"><use href="icons.svg#ic-tabler-file-search-outline"></use></svg><strong>没有找到匹配的笔记</strong><span>换一个关键词试试，可以搜索标题、标签或正文。</span></div>';
      dom.noteSearch.removeAttribute("aria-activedescendant");
      return;
    }
    let selected = 0;
    if (selectId) {
      const found = entries.findIndex((entry) => entry.id === selectId);
      if (found >= 0) selected = found;
    } else {
      selected = Math.min(Math.max(0, state.searchSelected), entries.length - 1);
    }
    state.searchSelected = selected;
    dom.searchSummary.textContent = query ? `找到 ${entries.length} 篇笔记` : `全部笔记 · ${entries.length} 篇`;
    dom.searchResults.innerHTML = entries
      .map((entry, index) => {
        const snippet = makeSearchSnippet(entry, query);
        const path =
          entry.tag && entry.tag !== entry.folder
            ? `${highlightMatch(entry.folder || "未分组", query)}<span class="sep" aria-hidden="true">/</span>${highlightMatch(entry.tag, query)}`
            : highlightMatch(entry.folder || entry.tag || "未分组", query);
        return (
          `<div class="search-result${index === selected ? " is-selected" : ""}" id="search-option-${escapeHtml(entry.id)}" role="option" aria-selected="${index === selected}" data-note-id="${escapeHtml(entry.id)}" data-index="${index}">` +
          '<span class="search-result-icon" aria-hidden="true"><svg class="icon"><use href="icons.svg#ic-tabler-file-outline"></use></svg></span>' +
          '<span class="search-result-copy">' +
          `<span class="search-result-title">${highlightMatch(entry.title, query)}</span>` +
          `<span class="search-result-sub"><span class="search-result-path">${path}</span>${snippet ? `<span class="search-result-snippet">${highlightMatch(snippet, query)}</span>` : ""}</span>` +
          "</span>" +
          '<span class="search-result-enter" aria-hidden="true">↵</span>' +
          "</div>"
        );
      })
      .join("");
    syncSearchSelection(false);
  }

  function moveSearchSelection(delta) {
    const count = state.searchEntries.length;
    if (!count) return;
    state.searchSelected = (state.searchSelected + delta + count) % count;
    syncSearchSelection(true);
  }

  function openSearch() {
    if (state.searchOpen) {
      dom.noteSearch.focus({ preventScroll: true });
      dom.noteSearch.select();
      return;
    }
    const before = document.activeElement;
    closeAllPopovers();
    if (dom.app.classList.contains("library-hidden")) setLibraryVisible(true);
    const current = document.activeElement;
    const usable = (el) =>
      el instanceof HTMLElement &&
      el !== document.body &&
      document.contains(el) &&
      !dom.searchOverlay.contains(el) &&
      !el.closest(".popover");
    state.searchReturnFocus = usable(current) ? current : usable(before) ? before : dom.searchToggle;
    state.searchOpen = true;
    dom.noteSearch.value = "";
    dom.noteSearch.setAttribute("aria-expanded", "true");
    dom.searchOverlay.hidden = false;
    dom.searchResults.scrollTop = 0;
    renderSearchResults({ selectId: state.activeTabId });
    window.requestAnimationFrame(() => {
      dom.noteSearch.focus({ preventScroll: true });
      dom.noteSearch.select();
    });
  }

  function closeSearch({ restoreFocus = true } = {}) {
    if (!state.searchOpen) return;
    state.searchOpen = false;
    const returnTarget = state.searchReturnFocus;
    state.searchReturnFocus = null;
    dom.searchOverlay.hidden = true;
    dom.noteSearch.value = "";
    dom.noteSearch.setAttribute("aria-expanded", "false");
    dom.noteSearch.removeAttribute("aria-activedescendant");
    dom.searchClear.hidden = true;
    dom.searchResults.innerHTML = "";
    dom.searchSummary.textContent = "全部笔记";
    state.searchEntries = [];
    state.searchSelected = -1;
    if (!restoreFocus) return;
    if (returnTarget instanceof HTMLElement && document.contains(returnTarget) && returnTarget.offsetParent !== null && !returnTarget.closest("[inert]")) {
      returnTarget.focus({ preventScroll: true });
    } else {
      dom.searchToggle.focus({ preventScroll: true });
    }
  }

  function openSearchResult(id) {
    if (!state.notes[id]) return;
    closeSearch({ restoreFocus: false });
    openNote(id);
    window.requestAnimationFrame(() => {
      const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
      if (activeTab) activeTab.focus({ preventScroll: true });
    });
  }

  function syncResizeHint(clientX, clientY, shouldHide) {
    if (!shouldHide) {
      dom.sidebarResizeHint.hidden = true;
      return;
    }
    dom.sidebarResizeHint.hidden = false;
    const width = dom.sidebarResizeHint.offsetWidth || 112;
    dom.sidebarResizeHint.style.left = `${Math.min(window.innerWidth - width - 8, Math.max(12, Math.round(clientX + 14)))}px`;
    dom.sidebarResizeHint.style.top = `${Math.max(52, Math.min(window.innerHeight - 24, Math.round(clientY)))}px`;
  }

  function beginLibraryResize(event) {
    if (event.button !== 0 || !event.isPrimary) return;
    state.libraryDrag = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: state.libraryWidth,
      rawWidth: state.libraryWidth,
      wantsHide: false,
    };
    dom.app.classList.add("is-resizing-library");
    dom.libraryResizer.classList.add("is-dragging");
    try {
      dom.libraryResizer.setPointerCapture(event.pointerId);
    } catch (_error) {
      // Synthetic pointer events may not support capture; window listeners still track the drag.
    }
    closeAllPopovers();
    event.preventDefault();
  }

  function moveLibraryResize(event) {
    const drag = state.libraryDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    event.preventDefault();
    drag.rawWidth = drag.startWidth + (event.clientX - drag.startX);
    const live = Math.max(LIBRARY_WIDTH.min, Math.min(LIBRARY_WIDTH.max, Math.round(drag.rawWidth)));
    dom.app.style.setProperty("--left-w", `${live}px`);
    dom.libraryResizer.setAttribute("aria-valuenow", String(live));
    drag.wantsHide = drag.rawWidth < LIBRARY_WIDTH.hideBelow;
    dom.app.classList.toggle("would-hide-library", drag.wantsHide);
    syncResizeHint(event.clientX, event.clientY, drag.wantsHide);
  }

  function finishLibraryResize(event, { cancelled = false } = {}) {
    const drag = state.libraryDrag;
    if (!drag || (event && event.pointerId !== undefined && event.pointerId !== drag.pointerId)) return;
    state.libraryDrag = null;
    dom.app.classList.remove("is-resizing-library", "would-hide-library");
    dom.libraryResizer.classList.remove("is-dragging");
    dom.sidebarResizeHint.hidden = true;
    if (cancelled) {
      setLibraryWidth(state.libraryWidth);
      return;
    }
    if (drag.wantsHide) {
      setLibraryVisible(false);
      dom.libraryToggle.focus({ preventScroll: true });
      setLibraryWidth(state.libraryWidth);
      showToast("已隐藏左栏 · Ctrl+\\ 可再次打开");
      return;
    }
    setLibraryWidth(drag.rawWidth);
  }

  function handleResizeKey(event) {
    if (event.key === "Enter") {
      event.preventDefault();
      toggleLibrary();
      return;
    }
    let next = state.libraryWidth;
    if (event.key === "ArrowLeft") {
      next -= LIBRARY_WIDTH.step;
    } else if (event.key === "ArrowRight") next += LIBRARY_WIDTH.step;
    else if (event.key === "Home") next = LIBRARY_WIDTH.min;
    else if (event.key === "End") next = LIBRARY_WIDTH.max;
    else return;
    event.preventDefault();
    setLibraryWidth(next);
  }

  /* ─────────────────────────  App pages  ───────────────────────── */

  function setTreeGroupOpen(group, open) {
    if (!group) return;
    const folder = $(".folder-row", group);
    const children = $(".tree-children", group);
    group.classList.toggle("is-open", open);
    if (folder) folder.setAttribute("aria-expanded", String(open));
    if (children) children.hidden = !open;
  }

  function noteFilterKey(value) {
    return typeof value === "string" && Object.prototype.hasOwnProperty.call(NOTE_FILTER_LABELS, value)
      ? value
      : "all";
  }

  function noteFilterStatusLabel(filter) {
    if (filter === "all") return "全部笔记";
    if (filter === "review") return "仅显示评审";
    return `评审 · ${NOTE_FILTER_LABELS[filter]}`;
  }

  function noteMatchesFilter(noteOrId, filter) {
    if (filter === "all") return true;
    const note = typeof noteOrId === "string" ? state.notes[noteOrId] : noteOrId;
    if (!note) return false;
    const categories = reviewCategoriesForNote(note);
    return filter === "review" ? categories.size > 0 : categories.has(filter);
  }

  function applyNoteFilter() {
    if (!dom.noteTree) return;
    const filter = noteFilterKey(state.noteFilter);
    state.noteFilter = filter;
    let visibleCount = 0;
    for (const row of $$(".note-row", dom.noteTree)) {
      const visible = noteMatchesFilter(row.dataset.note, filter);
      row.hidden = !visible;
      if (visible) visibleCount += 1;
    }
    for (const group of $$(".tree-group", dom.noteTree)) {
      const hasVisibleNote = $$(".note-row", group).some((row) => !row.hidden);
      group.hidden = filter !== "all" && !hasVisibleNote;
    }
    const emptyState = $("#treeFilterEmpty");
    if (emptyState) {
      const empty = NOTE_FILTER_EMPTY[filter];
      const showEmpty = filter !== "all" && visibleCount === 0 && Boolean(empty);
      emptyState.hidden = !showEmpty;
      if (showEmpty) {
        const title = $("#treeFilterEmptyTitle");
        const copy = $("#treeFilterEmptyCopy");
        if (title) title.textContent = empty.title;
        if (copy) copy.textContent = empty.copy;
      }
    }
    const active = filter !== "all";
    const currentLabel = noteFilterStatusLabel(filter);
    if (dom.workspaceFilterBtn) {
      dom.workspaceFilterBtn.classList.toggle("is-active", active);
      dom.workspaceFilterBtn.setAttribute("aria-pressed", String(active));
      dom.workspaceFilterBtn.setAttribute("aria-label", `筛选笔记，当前${currentLabel}`);
      dom.workspaceFilterBtn.title = "视图选项";
    }
    if (dom.workspaceFilterPop) {
      const reviewBranchSelected = filter !== "all" && filter !== "review";
      for (const option of $$("[data-note-filter-option]", dom.workspaceFilterPop)) {
        const key = option.dataset.noteFilterOption;
        const selected = key === filter || (key === "review" && reviewBranchSelected);
        option.classList.toggle("is-selected", selected);
        option.setAttribute("aria-checked", String(selected));
      }
      const counts = currentReviewFilterCounts();
      for (const count of $$("[data-filter-count]", dom.workspaceFilterPop)) {
        const key = count.dataset.filterCount;
        const value = Number(counts[key] || 0);
        count.textContent = String(value);
        count.setAttribute("aria-label", `${value} 篇笔记`);
      }
    }
  }

  function setNoteFilter(next) {
    const target = noteFilterKey(next);
    if (target === state.noteFilter) {
      applyNoteFilter();
      return;
    }
    const groups = $$(".tree-group", dom.noteTree);
    if (target === "all") {
      if (state.treeOpenBeforeFilter) {
        for (const group of groups) {
          if (Object.prototype.hasOwnProperty.call(state.treeOpenBeforeFilter, group.dataset.folder)) {
            setTreeGroupOpen(group, state.treeOpenBeforeFilter[group.dataset.folder]);
          }
        }
        state.treeOpenBeforeFilter = null;
      }
      state.noteFilter = target;
      applyNoteFilter();
      return;
    }
    if (state.noteFilter === "all") {
      state.treeOpenBeforeFilter = {};
      for (const group of groups) {
        const folder = $(".folder-row", group);
        state.treeOpenBeforeFilter[group.dataset.folder] = Boolean(
          folder && folder.getAttribute("aria-expanded") === "true"
        );
      }
    }
    state.noteFilter = target;
    for (const group of groups) {
      const hasMatch = $$(".note-row", group).some((row) => noteMatchesFilter(row.dataset.note, target));
      setTreeGroupOpen(group, hasMatch);
    }
    applyNoteFilter();
  }

  function positionWorkspaceFilterPop() {
    if (!dom.workspaceFilterPop || dom.workspaceFilterPop.hidden) return;
    const rect = dom.workspaceFilterBtn.getBoundingClientRect();
    const width = dom.workspaceFilterPop.offsetWidth || 200;
    const left = Math.min(Math.max(10, rect.right - width), window.innerWidth - width - 8);
    dom.workspaceFilterPop.style.left = `${Math.round(left)}px`;
    dom.workspaceFilterPop.style.top = `${Math.round(rect.bottom + 6)}px`;
  }

  function updateNavBadges() {
    const unread = pageState.notifications.items.filter((item) => item.unread).length;
    const dot = $("#notificationsNavDot");
    const trigger = $('.nav-item[data-view="notifications"]');
    if (dot) dot.hidden = unread === 0;
    if (trigger) trigger.setAttribute("aria-label", unread ? `通知，${unread} 条未读` : "通知");
  }

  /* Graph */

  function graphNodeTitle(id) {
    return (state.notes[id]?.title || "").trim() || "未命名笔记";
  }

  function graphNeighbors(id) {
    return GRAPH_EDGES
      .filter((edge) => edge.a === id || edge.b === id)
      .map((edge) => ({ id: edge.a === id ? edge.b : edge.a, type: edge.type }));
  }

  function graphNodeKind(node) {
    if (node.degree === 0) return "孤立节点";
    return node.id === "knowledge-web" ? "中心节点" : "相连节点";
  }

  function graphNodes() {
    return GRAPH_STARS.map((star) => ({
      ...star,
      title: graphNodeTitle(star.id),
      tag: state.notes[star.id]?.tag || "未分组",
      degree: graphNeighbors(star.id).length,
    }));
  }

  function renderGraph() {
    const stars = $("#graphStars");
    if (!stars) return;
    graphView.nodes = graphNodes();
    graphView.hoverId = "";
    graphView.keyId = "";
    graphView.nodeButtons = new Map();
    if (pageState.graph.selected && !graphView.nodes.some((node) => node.id === pageState.graph.selected)) {
      pageState.graph.selected = null;
    }
    stars.innerHTML = graphView.nodes
      .map((node) => {
        const kind = graphNodeKind(node);
        const label = `${node.title}，${kind}，${node.degree ? `${node.degree} 条链接` : "暂无链接"}`;
        const classes = [
          "graph-star",
          node.id === "knowledge-web" ? "is-hub" : "",
          node.degree === 0 ? "is-isolated" : "",
        ].filter(Boolean).join(" ");
        return (
          `<button class="${classes}" type="button" data-graph-node="${escapeHtml(node.id)}" aria-label="${escapeHtml(label)}" aria-pressed="false">` +
          `<span class="graph-star-label" aria-hidden="true">${escapeHtml(node.title)}</span>` +
          `</button>`
        );
      })
      .join("");
    $$(".graph-star", stars).forEach((button) => {
      const id = button.dataset.graphNode;
      graphView.nodeButtons.set(id, button);
      button.addEventListener("pointerenter", () => {
        if (graphView.dragging || graphView.hoverId === id) return;
        graphView.hoverId = id;
        syncGraphNodeStates();
      });
      button.addEventListener("pointerleave", () => {
        if (graphView.hoverId !== id) return;
        graphView.hoverId = "";
        syncGraphNodeStates();
      });
      button.addEventListener("focus", () => {
        if (graphView.keyId === id) return;
        graphView.keyId = id;
        syncGraphNodeStates();
      });
      button.addEventListener("blur", () => {
        if (graphView.keyId !== id) return;
        graphView.keyId = "";
        syncGraphNodeStates();
      });
    });
    $("#graphSummary").textContent = `${graphView.nodes.length} 篇笔记 · ${GRAPH_EDGES.length} 条链接`;
    syncGraphNodeStates();
    renderGraphInspector();
    updateGraphZoomButtons();
    if (state.view === "graph") ensureGraphLoop();
  }

  function syncGraphNodeStates() {
    const selected = pageState.graph.selected || "";
    for (const [id, button] of graphView.nodeButtons) {
      button.classList.toggle("is-selected", id === selected);
      button.classList.toggle("is-hovered", id === graphView.hoverId);
      button.setAttribute("aria-pressed", String(id === selected));
    }
  }

  function renderGraphInspector() {
    const detail = $("#graphDetail");
    const hint = $("#graphHint");
    if (!detail) return;
    const node = graphView.nodes.find((entry) => entry.id === pageState.graph.selected);
    if (!node) {
      detail.hidden = true;
      detail.innerHTML = "";
      if (hint) hint.hidden = false;
      return;
    }
    const links = graphNeighbors(node.id);
    if (hint) hint.hidden = true;
    detail.hidden = false;
    const kind = graphNodeKind(node);
    const neighbors = links.length
      ? `<div class="graph-inspector-links" role="group" aria-label="相邻笔记">` +
        links
          .map(
            (link) =>
              `<button class="graph-neighbor" type="button" data-graph-select="${escapeHtml(link.id)}"><svg class="icon" aria-hidden="true"><use href="icons.svg#ic-tabler-link-outline"></use></svg><span>${escapeHtml(graphNodeTitle(link.id))}</span></button>`
          )
          .join("") +
        `</div>`
      : `<p class="graph-inspector-empty">还没有与其它笔记建立链接。</p>`;
    detail.innerHTML =
      `<div class="graph-inspector-top"><span class="graph-inspector-kind">${kind}</span>` +
      `<button class="graph-inspector-close" type="button" data-graph-close aria-label="关闭节点详情" title="关闭 (Esc)"><svg class="icon" aria-hidden="true"><use href="icons.svg#ic-tabler-x-outline"></use></svg></button></div>` +
      `<h2 class="graph-inspector-title">${escapeHtml(node.title)}</h2>` +
      `<div class="graph-inspector-meta"><span class="graph-inspector-tag">${escapeHtml(node.tag)}</span><span>${links.length ? `${links.length} 条链接` : "暂无链接"}</span></div>` +
      neighbors +
      `<div class="graph-inspector-actions"><button class="graph-open" type="button" data-graph-open="${escapeHtml(node.id)}"><span>打开笔记</span><svg class="icon" aria-hidden="true"><use href="icons.svg#ic-tabler-chevron-right-outline"></use></svg></button></div>`;
  }

  function selectGraphNode(id, { focusNode = false } = {}) {
    if (!graphView.nodes.some((node) => node.id === id)) return;
    const active = document.activeElement;
    if (
      !focusNode &&
      active instanceof Element &&
      active.classList.contains("graph-star") &&
      active.dataset.graphNode !== id
    ) {
      focusNode = true;
    }
    pageState.graph.selected = id;
    syncGraphNodeStates();
    renderGraphInspector();
    if (focusNode) {
      const button = graphView.nodeButtons.get(id);
      if (button) button.focus({ preventScroll: true });
    }
  }

  function clearGraphSelection() {
    if (!pageState.graph.selected) return;
    pageState.graph.selected = null;
    syncGraphNodeStates();
    renderGraphInspector();
  }

  function projectGraphPoint(point, orbit, centerX, centerY, scale) {
    const x1 = point.x * orbit.cosY + point.z * orbit.sinY;
    const z1 = -point.x * orbit.sinY + point.z * orbit.cosY;
    const y2 = point.y * orbit.cosX - z1 * orbit.sinX;
    const z2 = point.y * orbit.sinX + z1 * orbit.cosX;
    const perspective = 1 / (1 + z2 * 0.16);
    return {
      x: centerX + x1 * scale * perspective,
      y: centerY + y2 * scale * perspective,
      perspective,
      depth: z2,
    };
  }

  function drawGraphDust(ctx, orbit, width, height, centerX, centerY, scale) {
    for (const dust of GRAPH_DUST) {
      const point = projectGraphPoint(dust, orbit, centerX, centerY, scale);
      if (point.x < -8 || point.x > width + 8 || point.y < -8 || point.y > height + 8) continue;
      const depth = Math.min(1, Math.max(0.38, point.perspective * 0.82));
      ctx.beginPath();
      ctx.arc(point.x, point.y, dust.size * (0.72 + point.perspective * 0.28), 0, GRAPH_TAU);
      ctx.fillStyle = `rgba(255,255,255,${(dust.alpha * depth).toFixed(3)})`;
      ctx.fill();
    }
  }

  function drawGraphEdges(ctx, projected, focusId, now) {
    const reducesMotion = graphView.reducedMotion.matches;
    GRAPH_EDGES.forEach((edge, index) => {
      const from = projected.get(edge.a);
      const to = projected.get(edge.b);
      if (!from || !to) return;
      const active = Boolean(focusId) && (edge.a === focusId || edge.b === focusId);
      const dimmed = Boolean(focusId) && !active;
      const perspective = Math.min(1.12, Math.max(0.72, (from.perspective + to.perspective) / 2));
      const startAlpha = (focusId ? (active ? 0.56 : 0.035) : 0.25) * perspective;
      const endAlpha = (focusId ? (active ? 0.22 : 0.02) : 0.08) * perspective;
      const gradient = ctx.createLinearGradient(from.x, from.y, to.x, to.y);
      gradient.addColorStop(0, `rgba(255,255,255,${startAlpha.toFixed(3)})`);
      gradient.addColorStop(1, `rgba(255,255,255,${endAlpha.toFixed(3)})`);
      ctx.beginPath();
      ctx.moveTo(from.x, from.y);
      ctx.lineTo(to.x, to.y);
      ctx.strokeStyle = gradient;
      ctx.lineWidth = active ? 1.25 : 1;
      ctx.stroke();
      if (reducesMotion || dimmed) return;
      const progress = ((now * 0.000045 + index * 0.27) % 1 + 1) % 1;
      const px = from.x + (to.x - from.x) * progress;
      const py = from.y + (to.y - from.y) * progress;
      ctx.beginPath();
      ctx.arc(px, py, active ? 1.85 : 1.15, 0, GRAPH_TAU);
      ctx.fillStyle = `rgba(255,255,255,${((active ? 0.88 : 0.5) * perspective).toFixed(3)})`;
      ctx.fill();
    });
  }

  function drawGraphNodes(ctx, projected, focusId, focusSet, fit) {
    const ordered = [...projected.values()].sort((a, b) => b.depth - a.depth);
    const maxDegree = Math.max(1, ...graphView.nodes.map((node) => node.degree));
    const fitWeight = Math.max(0.84, Math.min(1.08, fit));
    const zoomWeight = Math.pow(graphView.zoom, 0.7);
    for (const point of ordered) {
      const node = point.node;
      const related = !focusSet || focusSet.has(node.id);
      const selected = node.id === pageState.graph.selected;
      const active = node.id === focusId;
      const alpha = (related ? 1 : 0.24) * Math.min(1, Math.max(0.56, point.perspective));
      const heat = node.degree / maxDegree;
      const baseRadius = node.id === "knowledge-web" ? 8.8 : node.degree === 0 ? 3.2 : 4.5;
      const radius = baseRadius * fitWeight * zoomWeight * point.perspective;
      const glowRadius = radius * (node.id === "knowledge-web" ? 7.2 : node.degree === 0 ? 3.9 : 5);
      const glowStrength = (0.15 + 0.19 * heat) * (related ? 1 : 0.28);
      ctx.save();
      ctx.globalAlpha = alpha;
      const glow = ctx.createRadialGradient(point.x, point.y, 0, point.x, point.y, glowRadius);
      glow.addColorStop(0, `rgba(255,255,255,${glowStrength.toFixed(3)})`);
      glow.addColorStop(0.36, `rgba(255,255,255,${(glowStrength * 0.3).toFixed(3)})`);
      glow.addColorStop(1, "rgba(255,255,255,0)");
      ctx.fillStyle = glow;
      ctx.beginPath();
      ctx.arc(point.x, point.y, glowRadius, 0, GRAPH_TAU);
      ctx.fill();
      ctx.beginPath();
      ctx.arc(point.x, point.y, radius, 0, GRAPH_TAU);
      ctx.fillStyle = node.id === "knowledge-web" ? "#f4f4f4" : node.degree === 0 ? "#9d9d9d" : "#dddddd";
      ctx.fill();
      if (node.degree === 0) {
        ctx.beginPath();
        ctx.arc(point.x, point.y, radius + 3.5, 0, GRAPH_TAU);
        ctx.strokeStyle = "rgba(255,255,255,0.24)";
        ctx.lineWidth = 0.8;
        ctx.stroke();
      }
      if (active) {
        ctx.beginPath();
        ctx.arc(point.x, point.y, radius + (selected ? 7.2 : 6.4), 0, GRAPH_TAU);
        ctx.strokeStyle = `rgba(255,255,255,${selected ? 0.66 : 0.46})`;
        ctx.lineWidth = 1;
        ctx.stroke();
      }
      ctx.restore();
    }
    return ordered;
  }

  function drawGraphFrame(now) {
    const canvas = $("#graphRender");
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) return;
    const dpr = Math.min(2, Math.max(1, window.devicePixelRatio || 1));
    const pixelWidth = Math.round(rect.width * dpr);
    const pixelHeight = Math.round(rect.height * dpr);
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const width = rect.width;
    const height = rect.height;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    const fit = Math.min(width / 960, height / 700, 1.05);
    const scale = GRAPH_SPREAD * fit * graphView.zoom;
    const centerX = width / 2;
    const centerY = height / 2;
    const orbit = {
      cosY: Math.cos(graphView.yaw),
      sinY: Math.sin(graphView.yaw),
      cosX: Math.cos(graphView.pitch),
      sinX: Math.sin(graphView.pitch),
    };
    const projected = new Map();
    for (const node of graphView.nodes) {
      projected.set(node.id, { ...projectGraphPoint(node, orbit, centerX, centerY, scale), node });
    }
    drawGraphDust(ctx, orbit, width, height, centerX, centerY, scale);
    const focusId = graphView.hoverId || graphView.keyId || pageState.graph.selected || "";
    const focusSet = focusId ? new Set([focusId, ...graphNeighbors(focusId).map((link) => link.id)]) : null;
    drawGraphEdges(ctx, projected, focusId, now);
    const ordered = drawGraphNodes(ctx, projected, focusId, focusSet, fit);
    ordered.forEach((point, index) => {
      const button = graphView.nodeButtons.get(point.node.id);
      if (!button) return;
      button.style.transform = `translate3d(${point.x.toFixed(2)}px, ${point.y.toFixed(2)}px, 0) translate(-50%, -50%)`;
      button.style.zIndex = String(index + 1);
    });
  }

  function updateGraphZoomButtons() {
    const zoomOut = $("#graphZoomOut");
    const zoomIn = $("#graphZoomIn");
    if (zoomOut) zoomOut.disabled = graphView.zoom <= GRAPH_ZOOM_MIN + 0.001;
    if (zoomIn) zoomIn.disabled = graphView.zoom >= GRAPH_ZOOM_MAX - 0.001;
  }

  function setGraphZoom(value) {
    graphView.zoom = Math.min(GRAPH_ZOOM_MAX, Math.max(GRAPH_ZOOM_MIN, value));
    updateGraphZoomButtons();
  }

  function ensureGraphLoop() {
    if (graphView.rafId !== null) return;
    const tick = (now) => {
      graphView.rafId = null;
      if (state.view !== "graph" || !$("#graphPage") || $("#graphPage").hidden) {
        graphView.lastFrame = 0;
        return;
      }
      const delta = graphView.lastFrame ? Math.min(48, now - graphView.lastFrame) : 16;
      graphView.lastFrame = now;
      const canDrift =
        !graphView.dragging &&
        !graphView.reducedMotion.matches &&
        !pageState.graph.selected &&
        !graphView.hoverId &&
        !graphView.keyId;
      if (canDrift) graphView.yaw += delta * 0.000055;
      drawGraphFrame(now);
      graphView.rafId = window.requestAnimationFrame(tick);
    };
    graphView.rafId = window.requestAnimationFrame(tick);
  }

  function initGraphInteraction() {
    const page = $("#graphPage");
    const canvas = $("#graphCanvas");
    const stars = $("#graphStars");
    if (!page || !canvas || !stars) return;
    stars.addEventListener("click", (event) => {
      const button = event.target instanceof Element ? event.target.closest("[data-graph-node]") : null;
      if (!button) return;
      selectGraphNode(button.dataset.graphNode);
    });
    $("#graphDetail").addEventListener("click", (event) => {
      if (!(event.target instanceof Element)) return;
      if (event.target.closest("[data-graph-close]")) {
        const previous = pageState.graph.selected;
        clearGraphSelection();
        const button = graphView.nodeButtons.get(previous);
        if (button) button.focus({ preventScroll: true });
        return;
      }
      const open = event.target.closest("[data-graph-open]");
      if (open) {
        openNote(open.dataset.graphOpen);
        return;
      }
      const neighbor = event.target.closest("[data-graph-select]");
      if (neighbor) selectGraphNode(neighbor.dataset.graphSelect, { focusNode: true });
    });
    canvas.addEventListener("pointerdown", (event) => {
      if (event.pointerType === "mouse" && event.button !== 0) return;
      if (event.target instanceof Element && event.target.closest("button, .graph-inspector")) return;
      graphView.dragging = true;
      graphView.dragMoved = false;
      graphView.pointerId = event.pointerId;
      graphView.lastX = event.clientX;
      graphView.lastY = event.clientY;
      if (graphView.hoverId) {
        graphView.hoverId = "";
        syncGraphNodeStates();
      }
      canvas.classList.add("is-dragging");
      try {
        canvas.setPointerCapture(event.pointerId);
      } catch (_error) {
        // Pointer capture can be unavailable in synthetic input; window capture below is unnecessary for this prototype.
      }
    });
    canvas.addEventListener("pointermove", (event) => {
      if (!graphView.dragging || event.pointerId !== graphView.pointerId) return;
      const dx = event.clientX - graphView.lastX;
      const dy = event.clientY - graphView.lastY;
      graphView.lastX = event.clientX;
      graphView.lastY = event.clientY;
      if (Math.abs(dx) + Math.abs(dy) > 0.5) graphView.dragMoved = true;
      graphView.yaw += dx * 0.0055;
      graphView.pitch = Math.max(-1.25, Math.min(1.25, graphView.pitch + dy * 0.0055));
    });
    const finishDrag = (event) => {
      if (!graphView.dragging || event.pointerId !== graphView.pointerId) return;
      const moved = graphView.dragMoved;
      graphView.dragging = false;
      graphView.pointerId = null;
      canvas.classList.remove("is-dragging");
      try {
        canvas.releasePointerCapture(event.pointerId);
      } catch (_error) {
        // Ignore release errors when capture was not established.
      }
      if (event.type === "pointerup" && !moved) clearGraphSelection();
    };
    canvas.addEventListener("pointerup", finishDrag);
    canvas.addEventListener("pointercancel", finishDrag);
    canvas.addEventListener("wheel", (event) => {
      if (event.target instanceof Element && event.target.closest(".graph-inspector")) return;
      event.preventDefault();
      setGraphZoom(graphView.zoom * Math.exp(-event.deltaY * 0.001));
    }, { passive: false });
    canvas.addEventListener("dblclick", (event) => {
      if (event.target instanceof Element && event.target.closest("button, .graph-inspector")) return;
      graphView.yaw = -0.3;
      graphView.pitch = 0.17;
      setGraphZoom(1);
    });
    $("#graphZoomOut").addEventListener("click", () => setGraphZoom(graphView.zoom / 1.16));
    $("#graphZoomIn").addEventListener("click", () => setGraphZoom(graphView.zoom * 1.16));
    page.addEventListener("keydown", (event) => {
      if (event.key !== "Escape" || !pageState.graph.selected) return;
      event.preventDefault();
      const previous = pageState.graph.selected;
      clearGraphSelection();
      const button = graphView.nodeButtons.get(previous);
      if (button) button.focus({ preventScroll: true });
    });
  }

  /* 评审分类：仅用于工作区筛选，不占用独立页面 */

  function reviewCategoryFor(note) {
    const meta = noteMetaFor(note);
    const today = localIsoDate();
    if (meta.supersededBy) return "inactive";
    if (meta.status !== "active") return "inactive";
    if (meta.expiresAt && meta.expiresAt <= today) return "expired";
    if (!note.verified) return "unverified";
    if (note.reviewRequired || trustStateFor(note) === "review") return "due";
    if (meta.reviewAfter && meta.reviewAfter <= today) return "due";
    return null;
  }

  function noteHasBrokenLink(note) {
    const titles = new Set(Object.values(state.notes).map((entry) => entry.title.trim() || "未命名笔记"));
    for (const block of note.blocks) {
      const htmls =
        block.type === "tasks"
          ? (block.items || []).map((item) => item.html || "")
          : typeof block.html === "string"
            ? [block.html]
            : [];
      for (const html of htmls) {
        if (!html.includes("wikilink") && !html.includes("data-link")) continue;
        const template = document.createElement("template");
        template.innerHTML = html;
        for (const link of template.content.querySelectorAll(".wikilink, [data-link]")) {
          const target = String(link.dataset.link || link.textContent || "").trim();
          if (target && !titles.has(target)) return true;
        }
      }
    }
    return false;
  }

  function reviewCategoriesForNote(note) {
    const categories = new Set();
    const category = reviewCategoryFor(note);
    if (category) categories.add(category);
    if (noteHasBrokenLink(note)) categories.add("link");
    return categories;
  }

  function currentReviewFilterCounts() {
    const counts = { review: 0, due: 0, unverified: 0, expired: 0, inactive: 0, link: 0 };
    for (const note of Object.values(state.notes)) {
      const categories = reviewCategoriesForNote(note);
      if (categories.size) counts.review += 1;
      for (const category of categories) {
        if (Object.prototype.hasOwnProperty.call(counts, category)) counts[category] += 1;
      }
    }
    return counts;
  }

  /* Notifications */

  function notificationItemMarkup(item) {
    return (
      `<article class="notice-item${item.unread ? " is-unread" : ""}" data-notice-id="${escapeHtml(item.id)}">` +
      `<span class="notice-dot" aria-hidden="true"></span>` +
      `<div class="notice-body">` +
      `<div class="notice-meta"><span class="notice-kind">${escapeHtml(item.kind)}</span><span>${escapeHtml(item.time)}</span>${item.unread ? "<span>· 未读</span>" : ""}</div>` +
      `<h2>${escapeHtml(item.title)}</h2>` +
      `<p>${escapeHtml(item.body)}</p>` +
      `<button class="quiet-link" type="button" data-notice-action="${escapeHtml(item.target)}" data-notice-open="${escapeHtml(item.id)}"><span>${escapeHtml(item.action)}</span><svg class="icon" aria-hidden="true"><use href="icons.svg#ic-tabler-chevron-right-outline"></use></svg></button>` +
      `</div></article>`
    );
  }

  function renderNotifications() {
    if (!$("#notificationList")) return;
    const ns = pageState.notifications;
    const unread = ns.items.filter((item) => item.unread).length;
    $("#noticeAllCount").textContent = String(ns.items.length);
    $("#noticeUnreadCount").textContent = String(unread);
    $$("[data-notice-filter]").forEach((button) => {
      const active = button.dataset.noticeFilter === ns.filter;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", String(active));
    });
    const readAll = $("#notificationsReadAllBtn");
    if (readAll) readAll.disabled = unread === 0;
    const visible = ns.filter === "unread" ? ns.items.filter((item) => item.unread) : ns.items;
    const list = $("#notificationList");
    const empty = $("#noticeEmpty");
    if (!visible.length) {
      list.innerHTML = "";
      empty.hidden = false;
    } else {
      empty.hidden = true;
      const groups = [];
      for (const item of visible) {
        let group = groups.find((entry) => entry.name === item.group);
        if (!group) {
          group = { name: item.group, items: [] };
          groups.push(group);
        }
        group.items.push(item);
      }
      list.innerHTML = groups
        .map(
          (group) =>
            `<section class="notice-group" aria-label="${escapeHtml(group.name)}的通知"><span class="notice-group-label">${escapeHtml(group.name)}</span>${group.items.map(notificationItemMarkup).join("")}</section>`
        )
        .join("");
    }
    updateNavBadges();
  }

  function markNotificationRead(id) {
    const item = pageState.notifications.items.find((entry) => entry.id === id);
    if (!item) return null;
    item.unread = false;
    return item;
  }

  /* Settings */

  function renderSettings() {
    if (!$("#settingsModal")) return;
    const ss = pageState.settings;
    $$("[data-settings-tab]").forEach((button) => {
      const active = button.dataset.settingsTab === ss.tab;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-pressed", String(active));
    });
    $$("[data-settings-panel]").forEach((panel) => {
      panel.hidden = panel.dataset.settingsPanel !== ss.tab;
    });
    $$("[data-setting]").forEach((button) => {
      const value = Boolean(ss[button.dataset.setting]);
      button.setAttribute("aria-checked", String(value));
      if (button.dataset.setting === "write") button.disabled = !ss.http;
    });
    const httpConfig = $("#mcpHttpConfig");
    if (httpConfig) httpConfig.hidden = !ss.http;
    const port = $("#mcpPort");
    if (port) {
      port.disabled = !ss.http;
      if (document.activeElement !== port) port.value = ss.port;
    }
    const enabled = [];
    if (ss.stdio) enabled.push("本地 stdio");
    if (ss.http) enabled.push(`本机 HTTP 127.0.0.1:${ss.port}`);
    const badge = $("#mcpStatusBadge");
    if (badge) badge.textContent = enabled.length ? (ss.http && ss.write ? "可写" : "只读") : "已关闭";
    const status = $("#mcpStatusText");
    if (status) {
      status.textContent = enabled.length
        ? `${enabled.join(" 与 ")} 已开启 · ${ss.http && ss.write ? "允许 AI 修改笔记" : "只读访问"}`
        : "当前只读 · 本地 stdio 与本机 HTTP 均未开启";
    }
    const statusDot = $("#mcpStatusDot");
    if (statusDot) statusDot.classList.toggle("is-on", enabled.length > 0);

    const timeInput = $("#inspectTime");
    if (timeInput) {
      timeInput.disabled = !ss.inspectEnabled;
      if (document.activeElement !== timeInput) timeInput.value = ss.inspectTime;
    }
    $$(".scope-chip").forEach((chip) => {
      const on = Boolean(ss.scopes[chip.dataset.scope]);
      chip.classList.toggle("is-on", on);
      chip.setAttribute("aria-checked", String(on));
      chip.disabled = !ss.inspectEnabled;
    });
    const runBtn = $("#runInspectBtn");
    if (runBtn) {
      runBtn.disabled = ss.runningInspect || !ss.inspectEnabled;
      runBtn.classList.toggle("is-busy", ss.runningInspect);
      const label = $("span", runBtn);
      if (label) label.textContent = ss.runningInspect ? "正在巡检…" : "立即运行巡检";
    }
    const runCopy = $("#inspectRunCopy");
    if (runCopy) {
      runCopy.textContent = !ss.inspectEnabled
        ? "后台巡检已关闭；开启后才能立即运行。"
        : ss.runningInspect
          ? "正在检查待复核、链接与索引健康…"
          : "手动检查全部范围，结果会写入通知中心。";
    }
    const gen = $("#indexGeneration");
    if (gen) gen.textContent = String(ss.generation);
    const last = $("#indexLastCheck");
    if (last) last.textContent = ss.lastCheck;
    const indexBadge = $("#indexStateBadge");
    if (indexBadge) indexBadge.textContent = ss.rebuilding ? "重建中" : "已是最新";
    const rebuildBtn = $("#rebuildIndexBtn");
    if (rebuildBtn) {
      rebuildBtn.disabled = ss.rebuilding;
      rebuildBtn.classList.toggle("is-busy", ss.rebuilding);
      const label = $("span", rebuildBtn);
      if (label) label.textContent = ss.rebuilding ? "正在重建…" : "重建索引";
    }
  }

  function runInspection() {
    const ss = pageState.settings;
    if (!ss.inspectEnabled || ss.runningInspect) return;
    ss.runningInspect = true;
    renderSettings();
    window.setTimeout(() => {
      if (!ss.runningInspect) return;
      ss.runningInspect = false;
      const pending = REVIEW_NOTE_IDS.size;
      const manual = {
        id: "notice-manual",
        group: "今天",
        kind: "手动巡检",
        time: "刚刚",
        title: `手动巡检完成：${pending} 篇笔记需要评审`,
        body: `已检查 ${Object.keys(state.notes).length} 篇笔记，未发现索引异常。带标记的笔记可在工作区用「显示评审」筛选查看。`,
        action: "显示评审笔记",
        target: "filter:review",
        unread: true,
      };
      const existing = pageState.notifications.items.find((item) => item.id === manual.id);
      if (existing) Object.assign(existing, manual);
      else pageState.notifications.items.unshift(manual);
      const lastRun = $("#inspectLastRun");
      if (lastRun) lastRun.textContent = `刚刚 · 检查了 ${Object.keys(state.notes).length} 篇笔记`;
      renderSettings();
      renderNotifications();
      updateNavBadges();
      showToast("巡检完成：已写入通知中心");
    }, 650);
  }

  function rebuildIndex() {
    const ss = pageState.settings;
    if (ss.rebuilding) return;
    ss.rebuilding = true;
    renderSettings();
    window.setTimeout(() => {
      if (!ss.rebuilding) return;
      ss.rebuilding = false;
      ss.generation += 1;
      ss.lastCheck = "刚刚";
      renderSettings();
      showToast("索引已重建 · 缓存从 Markdown 重新生成");
    }, 600);
  }

  function initAppPages() {
    const graphPage = $("#graphPage");
    if (graphPage) {
      initGraphInteraction();
      $("#graphNewNoteBtn").addEventListener("click", createNewNote);
    }
    initInfoModal();

    const notificationsModal = $("#notificationsModal");
    if (notificationsModal) {
      $$("[data-notice-filter]", notificationsModal).forEach((button) => {
        button.addEventListener("click", () => {
          pageState.notifications.filter = button.dataset.noticeFilter;
          renderNotifications();
        });
      });
      $("#notificationsReadAllBtn").addEventListener("click", () => {
        const unread = pageState.notifications.items.some((item) => item.unread);
        if (!unread) return;
        pageState.notifications.items.forEach((item) => {
          item.unread = false;
        });
        renderNotifications();
        showToast("已将全部通知标为已读");
      });
      $("#noticeShowAllBtn").addEventListener("click", () => {
        pageState.notifications.filter = "all";
        renderNotifications();
      });
      $("#notificationList").addEventListener("click", (event) => {
        if (!(event.target instanceof Element)) return;
        const article = event.target.closest("[data-notice-id]");
        if (!article) return;
        const actionButton = event.target.closest("[data-notice-action]");
        const item = markNotificationRead(article.dataset.noticeId);
        const target = actionButton?.dataset.noticeAction || "";
        renderNotifications();
        if (!item || !target) return;
        if (target === "filter:review") {
          closeAppModals({ restoreFocus: false });
          if (dom.app.classList.contains("library-hidden")) setLibraryVisible(true);
          setView("editor");
          setNoteFilter("review");
          requestAnimationFrame(() => {
            if (dom.workspaceFilterBtn) dom.workspaceFilterBtn.focus({ preventScroll: true });
          });
        } else if (target.startsWith("note:")) {
          closeAppModals({ restoreFocus: false });
          openNote(target.slice(5));
          requestAnimationFrame(() => {
            const activeTab = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
            if (activeTab) activeTab.focus({ preventScroll: true });
          });
        } else if (target.startsWith("settings:")) {
          closeAppModals({ restoreFocus: false });
          pageState.settings.tab = target.split(":")[1] || "mcp";
          const settingsTrigger = $(".nav-item[data-view='settings']");
          openAppModal("settings", { returnFocus: settingsTrigger });
        }
      });
    }

    const settingsModal = $("#settingsModal");
    if (settingsModal) {
      $$("[data-settings-tab]", settingsModal).forEach((button) => {
        button.addEventListener("click", () => {
          pageState.settings.tab = button.dataset.settingsTab;
          renderSettings();
        });
      });
      $$("[data-setting]", settingsModal).forEach((button) => {
        button.addEventListener("click", () => {
          const ss = pageState.settings;
          const key = button.dataset.setting;
          if (key === "write" && !ss.http) return;
          ss[key] = button.getAttribute("aria-checked") !== "true";
          if (key === "http" && !ss.http) ss.write = false;
          renderSettings();
        });
      });
      $$(".scope-chip", settingsModal).forEach((chip) => {
        chip.addEventListener("click", () => {
          const ss = pageState.settings;
          if (!ss.inspectEnabled) return;
          ss.scopes[chip.dataset.scope] = !ss.scopes[chip.dataset.scope];
          renderSettings();
        });
      });
      $("#inspectTime").addEventListener("change", (event) => {
        pageState.settings.inspectTime = event.target.value || "09:30";
        renderSettings();
      });
      $("#inspectTime").addEventListener("input", (event) => {
        if (event.target.value) pageState.settings.inspectTime = event.target.value;
      });
      $("#mcpPort").addEventListener("input", (event) => {
        const digits = event.target.value.replace(/\D/g, "").slice(0, 5);
        event.target.value = digits;
        pageState.settings.port = digits;
        renderSettings();
      });
      $("#mcpPort").addEventListener("blur", () => {
        const ss = pageState.settings;
        const value = Number(ss.port);
        if (!Number.isInteger(value) || value < 1024 || value > 65535) {
          ss.port = "7420";
          showToast("端口需在 1024–65535 之间，已恢复为 7420");
        }
        renderSettings();
      });
      settingsModal.addEventListener("click", (event) => {
        if (!(event.target instanceof Element)) return;
        const action = event.target.closest("[data-setting-action]");
        if (!action) return;
        const ss = pageState.settings;
        const kind = action.dataset.settingAction;
        if (kind === "copy-stdio") {
          showToast("已复制本地 stdio 客户端配置");
        } else if (kind === "copy-token") {
          showToast("已复制本机 HTTP 访问令牌");
        } else if (kind === "rotate-token") {
          ss.tokenRotations += 1;
          showToast("已轮换访问令牌 · 旧令牌已失效");
        }
      });
      $("#runInspectBtn").addEventListener("click", runInspection);
      $("#rebuildIndexBtn").addEventListener("click", rebuildIndex);
      $("#openConfigFileBtn").addEventListener("click", () => {
        showToast("原型示意：真实应用会在此打开本机配置文件所在位置");
      });
    }

    for (const name of MODAL_NAMES) {
      const modal = $(`#${name}Modal`);
      if (!modal) continue;
      $$("[data-modal-close]", modal).forEach((button) => button.addEventListener("click", () => closeAppModals()));
    }

    // 弹窗没有遮罩层：点击弹窗外部的任意位置即收起；点击其导航触发按钮则由 click 切换，避免刚关闭又重开。
    document.addEventListener(
      "pointerdown",
      (event) => {
        if (event.target instanceof Element && event.target.closest(".overlay-scrollbar-layer")) return;
        if (!state.modal) return;
        if (!(event.target instanceof Element)) return;
        if (event.target.closest(".app-modal")) return;
        const trigger = $(`.nav-item[data-view="${state.modal}"]`);
        if (trigger && trigger.contains(event.target)) return;
        closeAppModals({ restoreFocus: false });
      },
      true
    );

    if (dom.workspaceFilterBtn && dom.workspaceFilterPop) {
      dom.workspaceFilterBtn.addEventListener("click", () => {
        const wasOpen = !dom.workspaceFilterPop.hidden;
        if (!wasOpen) applyNoteFilter();
        togglePopover(dom.workspaceFilterPop, dom.workspaceFilterBtn, { focusFirst: false });
        if (wasOpen) return;
        positionWorkspaceFilterPop();
        requestAnimationFrame(() => {
          const isCategory = state.noteFilter !== "all" && state.noteFilter !== "review";
          if (isCategory && dom.workspaceReviewPop) {
            openWorkspaceReviewSubmenu({ focusItem: true });
            return;
          }
          closeWorkspaceReviewSubmenu();
          const selected =
            $$("[data-note-filter-option]", dom.workspaceFilterPop).find(
              (option) =>
                option.getAttribute("aria-checked") === "true" &&
                !(dom.workspaceReviewPop && dom.workspaceReviewPop.contains(option))
            ) || $("[data-note-filter-option]", dom.workspaceFilterPop);
          if (selected) selected.focus({ preventScroll: true });
        });
      });
      dom.workspaceFilterPop.addEventListener("click", (event) => {
        if (!(event.target instanceof Element)) return;
        const option = event.target.closest("[data-note-filter-option]");
        if (!option) return;
        setNoteFilter(option.dataset.noteFilterOption);
        closeAllPopovers({ restoreFocus: true });
      });
      if (dom.workspaceReviewOption && dom.workspaceReviewPop) {
        dom.workspaceReviewOption.addEventListener("pointerenter", () => {
          if (dom.workspaceFilterPop.hidden) return;
          openWorkspaceReviewSubmenu();
        });
        dom.workspaceReviewOption.addEventListener("pointerleave", scheduleWorkspaceReviewClose);
        dom.workspaceReviewPop.addEventListener("pointerenter", cancelWorkspaceReviewClose);
        dom.workspaceReviewPop.addEventListener("pointerleave", scheduleWorkspaceReviewClose);
      }
      dom.workspaceFilterPop.addEventListener("keydown", (event) => {
        const key = event.key;
        const submenu = dom.workspaceReviewPop;
        const inSubmenu = Boolean(submenu && !submenu.hidden && submenu.contains(document.activeElement));
        if (key === "Escape") {
          if (inSubmenu) {
            event.preventDefault();
            event.stopPropagation();
            closeWorkspaceReviewSubmenu({ restoreFocus: true });
          }
          return;
        }
        if (key === "ArrowLeft" && inSubmenu) {
          event.preventDefault();
          event.stopPropagation();
          closeWorkspaceReviewSubmenu({ restoreFocus: true });
          return;
        }
        if (key === "ArrowRight" && !inSubmenu) {
          const active = document.activeElement;
          const onReview = Boolean(
            active instanceof HTMLElement && active.dataset.noteFilterOption === "review"
          );
          if (onReview) {
            event.preventDefault();
            openWorkspaceReviewSubmenu({ focusItem: true });
          }
          return;
        }
        if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(key)) return;
        const options = inSubmenu
          ? $$("[data-note-filter-option]", submenu)
          : $$("[data-note-filter-option]", dom.workspaceFilterPop).filter(
              (item) => !submenu || !submenu.contains(item)
            );
        if (!options.length) return;
        event.preventDefault();
        const index = options.indexOf(document.activeElement);
        let next = index < 0 ? 0 : index;
        if (key === "ArrowDown") next = (next + 1) % options.length;
        else if (key === "ArrowUp") next = (next - 1 + options.length) % options.length;
        else if (key === "Home") next = 0;
        else if (key === "End") next = options.length - 1;
        options[next].focus({ preventScroll: true });
      });
    }

    renderGraph();
    renderNotifications();
    renderSettings();
    updateNavBadges();
    applyNoteFilter();
  }

  /* ─────────────────────────  Editing helpers  ───────────────────────── */

  function insertLineBreak() {
    if (!document.execCommand("insertLineBreak")) {
      const selection = window.getSelection();
      if (!selection.rangeCount) return;
      const range = selection.getRangeAt(0);
      range.deleteContents();
      const br = document.createElement("br");
      range.insertNode(br);
      range.setStartAfter(br);
      range.collapse(true);
      selection.removeAllRanges();
      selection.addRange(range);
    }
  }

  /* ─────────────────────────  Events  ───────────────────────── */

  // Title, toolbar, search and navigation.
  dom.titleEl.addEventListener("input", () => {
    syncFromDOM();
    updateNoteTreeTitle(activeNote());
    updateDirtyUI();
    scheduleAutoSave();
  });

  dom.blocks.addEventListener("input", () => {
    syncFromDOM();
    updateOutlineLabels();
    updateDirtyUI();
    scheduleAutoSave();
  });

  $$(".mode-btn").forEach((button) => {
    button.addEventListener("click", () => switchMode(button.dataset.mode));
  });

  dom.verifyBtn.addEventListener("click", () => togglePopover(dom.verifyPop, dom.verifyBtn));
  dom.moreBtn.addEventListener("click", () => togglePopover(dom.moreMenu, dom.moreBtn));
  dom.aiAccessBtn.addEventListener("click", () => togglePopover(dom.aiPop, dom.aiAccessBtn));

  dom.verifyActionBtn.addEventListener("click", openPersonalVerifyModal);
  dom.verifyCancelBtn.addEventListener("click", () => closeAppModals());
  dom.verifyEditTitleBtn.addEventListener("click", () => {
    closeAppModals({ restoreFocus: false });
    switchMode("edit");
    window.requestAnimationFrame(() => {
      dom.titleEl.focus({ preventScroll: true });
      placeCaretAtEnd(dom.titleEl);
    });
  });
  dom.verifyForm.addEventListener("submit", (event) => {
    event.preventDefault();
    submitPersonalVerification();
  });
  dom.verifyBasisInput.addEventListener("input", clearVerifyErrors);
  dom.verifyReviewInput.addEventListener("input", clearVerifyErrors);

  $$("[data-close-pop]").forEach((button) => {
    button.addEventListener("click", () => {
      const pop = button.closest(".popover");
      if (!pop) return;
      const trigger = triggerForPopover(pop);
      pop.hidden = true;
      if (trigger) trigger.setAttribute("aria-expanded", "false");
      if (trigger) trigger.focus({ preventScroll: true });
    });
  });

  document.addEventListener("pointerdown", (event) => {
    const target = event.target;
    if (!(target instanceof Element)) return;
    if (target.closest(".overlay-scrollbar-layer")) return;
    if (target.closest(".popover")) return;
    if (target.closest("#verifyBtn, #moreBtn, #aiAccessBtn, #tabManagerBtn, #workspaceFilterBtn")) return;
    closeAllPopovers();
  });

  dom.moreMenu.addEventListener("click", (event) => {
    const item = event.target instanceof Element ? event.target.closest(".menu-item") : null;
    if (!item) return;
    const action = item.dataset.action;
    closeAllPopovers();
    if (action === "edit-info") openAppModal("info", { returnFocus: dom.moreBtn });
    else if (action === "copy-markdown") copyMarkdown();
    else if (action === "export-html") exportHtml();
    else if (action === "reset") {
      if (!isDirty()) {
        showToast("当前没有需要还原的改动");
        return;
      }
      openDialog({
        title: "还原到上次保存？",
        description: "尚未保存的修改会丢失，这一步无法撤销。",
        confirmLabel: "还原",
        onConfirm: restoreSaved,
      });
    }
  });

  dom.dialogCancel.addEventListener("click", () => closeDialog());
  dom.dialogConfirm.addEventListener("click", confirmDialogAction);
  dom.confirmDialog.addEventListener("pointerdown", (event) => {
    if (event.target === dom.confirmDialog) closeDialog();
  });

  // Task toggles and wikilinks inside the editable surface.
  dom.blocks.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const link = event.target.closest(".wikilink");
    if (link) {
      event.preventDefault();
      const targetTitle = String(link.dataset.link || link.textContent || "").trim();
      const target = findNoteByTitle(targetTitle);
      if (!target) {
        showToast(`没有找到《${targetTitle || "未命名笔记"}》对应的笔记`);
        return;
      }
      if (target.id === state.activeTabId) {
        showToast(`已在《${targetTitle}》`);
        return;
      }
      openNote(target.id);
      window.requestAnimationFrame(() => {
        const select = $(".doc-tab.is-active .doc-tab-select", dom.tabViewport);
        if (select) select.focus({ preventScroll: true });
      });
      return;
    }
    const box = event.target.closest(".task-box");
    if (!box || state.mode !== "edit") return;
    const li = box.closest(".task");
    if (!li) return;
    const done = !li.classList.contains("is-done");
    li.classList.toggle("is-done", done);
    box.setAttribute("aria-checked", String(done));
    const text = $(".task-text", li)?.textContent || "";
    box.setAttribute("aria-label", `${done ? "标记为未完成" : "标记为已完成"}：${text.trim()}`);
    syncFromDOM();
    updateDirtyUI();
    scheduleAutoSave();
  });

  // Contenteditable behaviour: plain text paste, controlled line breaks, inline emphasis.
  dom.sheet.addEventListener("keydown", (event) => {
    const editable = event.target instanceof Element ? event.target.closest('[contenteditable="true"]') : null;
    if (!editable) return;

    if (event.key === "Enter") {
      if (editable.id === "docTitle") {
        event.preventDefault();
        editable.blur();
        return;
      }
      if (editable.classList.contains("block-h2")) {
        event.preventDefault();
        return;
      }
      event.preventDefault();
      insertLineBreak();
      syncFromDOM();
      updateOutlineLabels();
      updateDirtyUI();
      scheduleAutoSave();
      return;
    }

    if ((event.ctrlKey || event.metaKey) && !event.altKey) {
      const key = event.key.toLowerCase();
      if (key === "b" || key === "i") {
        event.preventDefault();
        document.execCommand(key === "b" ? "bold" : "italic", false, null);
        syncFromDOM();
        updateDirtyUI();
        scheduleAutoSave();
      }
    }
  });

  dom.sheet.addEventListener("paste", (event) => {
    const editable = event.target instanceof Element ? event.target.closest('[contenteditable="true"]') : null;
    if (!editable) return;
    event.preventDefault();
    const text = (event.clipboardData || window.clipboardData).getData("text/plain") || "";
    const plain = editable.id === "docTitle" || editable.classList.contains("block-h2")
      ? text.replace(/\s+/g, " ")
      : text.replace(/\r\n?/g, "\n");
    document.execCommand("insertText", false, plain);
    syncFromDOM();
    updateOutlineLabels();
    updateDirtyUI();
    scheduleAutoSave();
  });

  dom.sheet.addEventListener("dragover", (event) => {
    if (event.target instanceof Element && event.target.closest('[contenteditable="true"]')) event.preventDefault();
  });

  dom.sheet.addEventListener("drop", (event) => {
    if (event.target instanceof Element && event.target.closest('[contenteditable="true"]')) event.preventDefault();
  });

  // Outline and context tabs.
  dom.outlineList.addEventListener("click", (event) => {
    const item = event.target instanceof Element ? event.target.closest(".outline-item") : null;
    if (!item || !item.dataset.target) return;
    jumpToHeading(item.dataset.target);
  });

  $$(".context-tab").forEach((button) => {
    button.addEventListener("click", () => setContextTab(button.dataset.tab));
  });

  dom.backlinksList.addEventListener("click", (event) => {
    const button = event.target instanceof Element ? event.target.closest("[data-backlink-source]") : null;
    if (!button) return;
    const sourceTitle = String(button.dataset.backlinkSource || "").trim();
    const target = findNoteByTitle(sourceTitle);
    if (!target) {
      showToast(`没有找到来源笔记《${sourceTitle || "未命名笔记"}》`);
      return;
    }
    if (target.id === state.activeTabId) {
      showToast(`已在《${sourceTitle}》`);
      return;
    }
    openNote(target.id);
    window.requestAnimationFrame(() => {
      if (state.view === "editor" && state.mode === "read") dom.verifyBtn.focus({ preventScroll: true });
    });
  });

  dom.docScroller.addEventListener(
    "scroll",
    () => {
      window.requestAnimationFrame(updateActiveHeadingFromScroll);
    },
    { passive: true }
  );

  // Library + context rail controls.
  dom.libraryToggle.addEventListener("click", toggleLibrary);
  dom.libraryResizer.addEventListener("pointerdown", beginLibraryResize);
  dom.libraryResizer.addEventListener("dblclick", () => setLibraryWidth(LIBRARY_WIDTH.default));
  dom.libraryResizer.addEventListener("keydown", handleResizeKey);
  window.addEventListener("pointermove", moveLibraryResize, { passive: false });
  window.addEventListener("pointerup", (event) => finishLibraryResize(event));
  window.addEventListener("pointercancel", (event) => finishLibraryResize(event, { cancelled: true }));
  dom.contextToggle.addEventListener("click", () => {
    setContextVisible(dom.app.classList.contains("context-hidden"));
  });

  dom.searchToggle.addEventListener("click", openSearch);
  dom.searchClear.addEventListener("click", () => {
    dom.noteSearch.value = "";
    state.searchSelected = 0;
    renderSearchResults();
    dom.noteSearch.focus({ preventScroll: true });
  });
  dom.searchCloseBtn.addEventListener("click", () => closeSearch());
  dom.searchOverlay.addEventListener("click", (event) => {
    if (event.target === dom.searchOverlay) closeSearch();
  });
  dom.searchResults.addEventListener("mousemove", (event) => {
    if (!(event.target instanceof Element)) return;
    const row = event.target.closest(".search-result");
    if (!row) return;
    const index = Number(row.dataset.index);
    if (Number.isInteger(index) && index !== state.searchSelected) {
      state.searchSelected = index;
      syncSearchSelection(false);
    }
  });
  dom.searchResults.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const row = event.target.closest(".search-result");
    if (row) openSearchResult(row.dataset.noteId);
  });
  dom.noteSearch.addEventListener("input", () => {
    state.searchSelected = 0;
    renderSearchResults();
  });
  dom.noteSearch.addEventListener("keydown", (event) => {
    if (!state.searchOpen) return;
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveSearchSelection(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveSearchSelection(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const entry = state.searchEntries[state.searchSelected];
      if (entry) openSearchResult(entry.id);
    }
  });

  dom.navItems = $$(".nav-item");
  dom.navItems.forEach((item) => {
    item.addEventListener("click", () => {
      const next = item.dataset.view;
      if (MODAL_NAMES.includes(next)) toggleAppModal(next);
      else if (next === "graph") openGraphTab();
      else if (state.view === next) setView("editor");
      else setView(next);
    });
  });

  dom.emptyPage.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const button = event.target.closest("[data-empty-action]");
    if (!button) return;
    const action = button.dataset.emptyAction;
    if (action === "new") {
      createNewNote();
      return;
    }
    if (MODAL_NAMES.includes(action)) openAppModal(action);
    else if (PAGE_NAMES.includes(action)) setView(action);
  });

  dom.noteTree.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;

    const folder = event.target.closest(".folder-row");
    if (folder) {
      const group = folder.closest(".tree-group");
      if (!group) return;
      setTreeGroupOpen(group, !group.classList.contains("is-open"));
      return;
    }

    const note = event.target.closest(".note-row");
    if (!note) return;
    openNote(note.dataset.note);
  });

  dom.docTabs.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const close = event.target.closest(".doc-tab-close");
    if (close) {
      event.stopPropagation();
      requestCloseTab(close.dataset.tabClose);
      return;
    }
    const select = event.target.closest(".doc-tab-select");
    if (!select) return;
    if (state.suppressTabClick) {
      state.suppressTabClick = false;
      return;
    }
    const target = select.dataset.tabTarget;
    if (isBlankTab(target)) activateBlankTab(target);
    else if (isGraphTab(target)) activateTab(target);
    else if (state.tabs.includes(target)) activateNoteTab(target);
    else openNote(target);
  });

  dom.docTabs.addEventListener("contextmenu", (event) => {
    if (!(event.target instanceof Element)) return;
    event.preventDefault();
    const tabEl = event.target.closest(".doc-tab");
    openTabContextMenu(tabEl ? tabEl.dataset.tabId : null, event.clientX, event.clientY);
  });

  dom.newTabBtn.addEventListener("click", openBlankTab);
  dom.tabManagerBtn.addEventListener("click", () => {
    if (!dom.tabManagerPop.hidden) {
      closeAllPopovers({ restoreFocus: true });
      return;
    }
    openTabManager();
  });

  dom.tabManagerList.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const close = event.target.closest("[data-manage-close]");
    if (close) {
      requestCloseTab(close.dataset.manageClose, { returnFocus: dom.tabManagerBtn });
      return;
    }
    const open = event.target.closest("[data-manage-open]");
    if (!open) return;
    closeAllPopovers();
    const targetId = open.dataset.manageOpen;
    if (isBlankTab(targetId)) activateBlankTab(targetId);
    else if (isGraphTab(targetId)) activateTab(targetId);
    else activateNoteTab(targetId);
  });

  dom.tabManagerPop.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const actionButton = event.target.closest("[data-tab-manager-action]");
    if (!actionButton) return;
    const action = actionButton.dataset.tabManagerAction;
    if (action === "close-others") {
      const targets = state.tabs.filter((id) => id !== state.activeTabId);
      requestCloseTabs(targets, { title: "关闭其它标签页？", returnFocus: dom.tabManagerBtn });
    } else if (action === "new-note") {
      createNewNote();
    } else if (action === "reopen") {
      reopenClosedTab();
    }
  });

  dom.tabContextMenu.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const item = event.target.closest("[data-tab-action]");
    if (!item || item.disabled) return;
    const action = item.dataset.tabAction;
    const tabId = item.dataset.contextTab;
    const index = state.tabs.indexOf(tabId);
    closeAllPopovers();
    if (action === "close-tab") requestCloseTab(tabId);
    else if (action === "close-others") {
      const targets = state.tabs.filter((id) => id !== tabId);
      requestCloseTabs(targets, { title: "关闭其它标签页？" });
    } else if (action === "close-right") {
      const targets = state.tabs.slice(index + 1);
      if (targets.length) requestCloseTabs(targets, { title: "关闭右侧标签页？" });
    } else if (action === "new-tab") createNewNote();
    else if (action === "reopen-tab") reopenClosedTab();
  });

  dom.tabViewport.addEventListener("auxclick", (event) => {
    if (event.button !== 1 || !(event.target instanceof Element)) return;
    const tabEl = event.target.closest(".doc-tab");
    if (!tabEl) return;
    event.preventDefault();
    requestCloseTab(tabEl.dataset.tabId);
  });

  dom.tabViewport.addEventListener(
    "wheel",
    (event) => {
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX) || dom.tabViewport.scrollWidth <= dom.tabViewport.clientWidth) return;
      event.preventDefault();
      dom.tabViewport.scrollLeft += event.deltaY;
    },
    { passive: false }
  );

  dom.tabViewport.addEventListener("pointerdown", beginTabDrag);
  window.addEventListener("pointermove", moveTabDrag, { passive: false });
  window.addEventListener("pointerup", (event) => finishTabDrag(event));
  window.addEventListener("pointercancel", (event) => finishTabDrag(event, { cancelled: true }));
  window.addEventListener("resize", () => {
    if (!dom.tabManagerPop.hidden) positionTabManager();
    positionWorkspaceFilterPop();
    if (dom.workspaceReviewPop && !dom.workspaceReviewPop.hidden) positionWorkspaceReviewSubmenu();
    if (!dom.tabContextMenu.hidden) closeAllPopovers();
  });

  // Global shortcuts.
  document.addEventListener("keydown", (event) => {
    if (event.isComposing || event.keyCode === 229) return;
    const modifier = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();

    if (state.modal) {
      const modal = $(`#${state.modal}Modal .app-modal`);
      if (event.key === "Escape") {
        event.preventDefault();
        closeAppModals();
        return;
      }
      if (event.key === "Tab" && modal) {
        const focusables = $$(
          'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
          modal
        ).filter((element) => element.offsetParent !== null);
        if (!focusables.length) {
          event.preventDefault();
          return;
        }
        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        const active = document.activeElement;
        const atDialogBoundary = active === modal;
        if (event.shiftKey) {
          if (active === first || atDialogBoundary || !modal.contains(active)) {
            event.preventDefault();
            last.focus({ preventScroll: true });
          }
        } else if (active === last || atDialogBoundary || !modal.contains(active)) {
          event.preventDefault();
          first.focus({ preventScroll: true });
        }
        return;
      }
      return;
    }

    if (state.searchOpen) {
      if (event.key === "Escape") {
        event.preventDefault();
        closeSearch();
        return;
      }
      if (modifier && !event.altKey && key === "k") {
        event.preventDefault();
        dom.noteSearch.focus({ preventScroll: true });
        dom.noteSearch.select();
        return;
      }
      if (event.key === "Tab") {
        if (!dom.searchDialog.contains(document.activeElement)) {
          event.preventDefault();
          dom.noteSearch.focus({ preventScroll: true });
          return;
        }
        if (event.shiftKey && document.activeElement === dom.noteSearch) {
          event.preventDefault();
          dom.searchCloseBtn.focus({ preventScroll: true });
          return;
        }
        if (!event.shiftKey && document.activeElement === dom.searchCloseBtn) {
          event.preventDefault();
          dom.noteSearch.focus({ preventScroll: true });
          return;
        }
      }
      return;
    }

    if (modifier && !event.altKey && key === "s") {
      event.preventDefault();
      saveNote();
      return;
    }
    if (modifier && !event.altKey && key === "k") {
      event.preventDefault();
      openSearch();
      return;
    }
    if (modifier && !event.altKey && event.key === "\\") {
      event.preventDefault();
      toggleLibrary();
      return;
    }
    if (event.key === "Escape") {
      if (!dom.confirmDialog.hidden) {
        event.preventDefault();
        closeDialog();
        return;
      }
      const anyOpen = popoverPairs.some(({ pop }) => !pop.hidden);
      if (anyOpen) {
        event.preventDefault();
        closeAllPopovers({ restoreFocus: true });
        return;
      }
      const active = document.activeElement;
      if (active instanceof HTMLElement && active.matches('[contenteditable="true"]')) {
        active.blur();
      }
    }
  });

  window.addEventListener("beforeunload", (event) => {
    flushAutoSave();
    if (
      !state.tabs.some(
        (id) => Boolean(state.notes[id]) && !isBlankTab(id) && isNoteDirty(state.notes[id])
      )
    ) {
      return;
    }
    event.preventDefault();
    event.returnValue = "";
  });

  /* ─────────────────────────  Overlay scrollbars  ───────────────────────── */

  const SCROLLBAR_AXES = ["y", "x"];
  const SCROLLBAR_ZONE = 13;
  const SCROLLBAR_TRACK_SIZE = 12;
  const SCROLLBAR_INSET = 4;
  const SCROLLBAR_HOLD_MS = 1100;
  const SCROLLBAR_FADE_MS = 140;

  function makeScrollbarAxisState() {
    return {
      target: null,
      timer: 0,
      pointerInZone: false,
      drag: null,
      lastScrollAt: 0,
    };
  }

  const scrollbarOverlay = {
    layer: null,
    tracks: {},
    geometry: { y: null, x: null },
    states: { y: makeScrollbarAxisState(), x: makeScrollbarAxisState() },
    pointer: { x: -1, y: -1 },
    rafId: null,
  };

  function scrollbarOverflowAllows(value) {
    return value === "auto" || value === "scroll" || value === "overlay";
  }

  function scrollbarAxisAvailable(element, axis) {
    if (!(element instanceof HTMLElement) || !element.isConnected) return false;
    const style = window.getComputedStyle(element);
    const overflow = axis === "y" ? style.overflowY : style.overflowX;
    if (!scrollbarOverflowAllows(overflow)) return false;
    const viewport = axis === "y" ? element.clientHeight : element.clientWidth;
    const content = axis === "y" ? element.scrollHeight : element.scrollWidth;
    return viewport > 0 && content > viewport + 1;
  }

  function clearScrollbarTimer(state) {
    if (!state.timer) return;
    window.clearTimeout(state.timer);
    state.timer = 0;
  }

  function ensureScrollbarLayer() {
    if (scrollbarOverlay.layer) return;
    const layer = document.createElement("div");
    layer.className = "overlay-scrollbar-layer";
    layer.id = "overlayScrollbars";
    layer.setAttribute("aria-hidden", "true");
    for (const axis of SCROLLBAR_AXES) {
      const track = document.createElement("div");
      track.className = "overlay-scrollbar";
      track.dataset.axis = axis;
      track.style.left = "-100px";
      track.style.top = "-100px";
      track.style.width = "0";
      track.style.height = "0";
      const thumb = document.createElement("div");
      thumb.className = "overlay-scrollbar-thumb";
      track.append(thumb);
      track.addEventListener("pointerdown", startScrollbarDrag);
      track.addEventListener("lostpointercapture", () => {
        if (scrollbarOverlay.states[axis].drag) finishScrollbarDrag(null);
      });
      track.addEventListener("wheel", handleScrollbarTrackWheel, { passive: false });
      layer.append(track);
      scrollbarOverlay.tracks[axis] = track;
    }
    document.body.append(layer);
    scrollbarOverlay.layer = layer;
  }

  function positionScrollbarAxis(axis) {
    const state = scrollbarOverlay.states[axis];
    const track = scrollbarOverlay.tracks[axis];
    const element = state.target;
    if (!element || !scrollbarAxisAvailable(element, axis)) return false;
    const rect = element.getBoundingClientRect();
    if (
      rect.width < 24 ||
      rect.height < 24 ||
      rect.right <= 0 ||
      rect.bottom <= 0 ||
      rect.left >= window.innerWidth ||
      rect.top >= window.innerHeight
    ) {
      return false;
    }
    const isVertical = axis === "y";
    const trackLength = (isVertical ? rect.height : rect.width) - SCROLLBAR_INSET * 2;
    if (trackLength < 24) return false;
    const viewportSize = isVertical ? element.clientHeight : element.clientWidth;
    const contentSize = isVertical ? element.scrollHeight : element.scrollWidth;
    const maxScroll = Math.max(1, contentSize - viewportSize);
    const scrollPos = Math.min(maxScroll, Math.max(0, isVertical ? element.scrollTop : element.scrollLeft));
    const thumbSize = Math.min(trackLength, Math.max(28, trackLength * (viewportSize / contentSize)));
    const travel = Math.max(0, trackLength - thumbSize);
    const thumbPos = travel > 0 ? travel * (scrollPos / maxScroll) : 0;
    const thumb = track.firstElementChild;
    if (isVertical) {
      const left = rect.right - SCROLLBAR_TRACK_SIZE - 1;
      const top = rect.top + SCROLLBAR_INSET;
      track.style.left = `${left}px`;
      track.style.top = `${top}px`;
      track.style.width = `${SCROLLBAR_TRACK_SIZE}px`;
      track.style.height = `${trackLength}px`;
      thumb.style.height = `${thumbSize}px`;
      thumb.style.top = `${thumbPos}px`;
      scrollbarOverlay.geometry.y = { trackStart: top, thumbSize, thumbPos, travel, maxScroll };
    } else {
      const left = rect.left + SCROLLBAR_INSET;
      const top = rect.bottom - SCROLLBAR_TRACK_SIZE - 1;
      track.style.left = `${left}px`;
      track.style.top = `${top}px`;
      track.style.width = `${trackLength}px`;
      track.style.height = `${SCROLLBAR_TRACK_SIZE}px`;
      thumb.style.width = `${thumbSize}px`;
      thumb.style.left = `${thumbPos}px`;
      scrollbarOverlay.geometry.x = { trackStart: left, thumbSize, thumbPos, travel, maxScroll };
    }
    return true;
  }

  function startScrollbarFrames() {
    if (scrollbarOverlay.rafId !== null) return;
    const tick = () => {
      scrollbarOverlay.rafId = null;
      let keepGoing = false;
      for (const axis of SCROLLBAR_AXES) {
        const state = scrollbarOverlay.states[axis];
        if (!state.target) continue;
        if (positionScrollbarAxis(axis)) keepGoing = true;
        else hideScrollbarAxis(axis);
      }
      if (keepGoing) scrollbarOverlay.rafId = window.requestAnimationFrame(tick);
    };
    scrollbarOverlay.rafId = window.requestAnimationFrame(tick);
  }

  function markScrollbarHovered(axis, hovered) {
    const track = scrollbarOverlay.tracks[axis];
    if (track) track.classList.toggle("is-hovered", Boolean(hovered));
  }

  function hideScrollbarAxis(axis) {
    const state = scrollbarOverlay.states[axis];
    const track = scrollbarOverlay.tracks[axis];
    clearScrollbarTimer(state);
    if (state.drag) return;
    state.target = null;
    state.pointerInZone = false;
    state.lastScrollAt = 0;
    scrollbarOverlay.geometry[axis] = null;
    if (track) track.classList.remove("is-visible", "is-hovered", "is-dragging");
  }

  function scheduleScrollbarHide(axis, delay = SCROLLBAR_HOLD_MS) {
    const state = scrollbarOverlay.states[axis];
    if (!state) return;
    clearScrollbarTimer(state);
    state.timer = window.setTimeout(() => {
      state.timer = 0;
      if (state.drag || state.pointerInZone) return;
      hideScrollbarAxis(axis);
    }, Math.max(0, delay));
  }

  function scrollbarPointerInZone(element, axis) {
    const rect = element.getBoundingClientRect();
    const { x, y } = scrollbarOverlay.pointer;
    if (axis === "y") {
      return x >= rect.right - SCROLLBAR_ZONE && x <= rect.right && y >= rect.top && y <= rect.bottom;
    }
    return y >= rect.bottom - SCROLLBAR_ZONE && y <= rect.bottom && x >= rect.left && x <= rect.right;
  }

  function openScrollbarAxis(axis, element) {
    const state = scrollbarOverlay.states[axis];
    const track = scrollbarOverlay.tracks[axis];
    if (state.target !== element) {
      state.target = element;
      scrollbarOverlay.geometry[axis] = null;
    }
    if (!positionScrollbarAxis(axis)) {
      hideScrollbarAxis(axis);
      return false;
    }
    track.classList.add("is-visible");
    track.classList.toggle("is-hovered", Boolean(state.pointerInZone));
    startScrollbarFrames();
    return true;
  }

  function findScrollbarHoverTargets(event) {
    const hits = {};
    for (const entry of event.composedPath()) {
      if (!(entry instanceof HTMLElement)) continue;
      if (entry === document.documentElement || entry === document.body) break;
      if (scrollbarOverlay.layer && scrollbarOverlay.layer.contains(entry)) continue;
      const rect = entry.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) continue;
      if (
        event.clientX < rect.left ||
        event.clientX > rect.right ||
        event.clientY < rect.top ||
        event.clientY > rect.bottom
      ) {
        continue;
      }
      if (
        !hits.x &&
        event.clientY >= rect.bottom - SCROLLBAR_ZONE &&
        scrollbarAxisAvailable(entry, "x")
      ) {
        hits.x = entry;
      }
      if (
        !hits.y &&
        event.clientX >= rect.right - SCROLLBAR_ZONE &&
        scrollbarAxisAvailable(entry, "y")
      ) {
        hits.y = entry;
      }
      if (hits.x && hits.y) break;
    }
    return hits;
  }

  function handleScrollbarPointerMove(event) {
    if (scrollbarOverlay.states.x.drag || scrollbarOverlay.states.y.drag) return;
    scrollbarOverlay.pointer.x = event.clientX;
    scrollbarOverlay.pointer.y = event.clientY;
    const target = event.target instanceof Element ? event.target : null;
    const onLayer = target ? target.closest(".overlay-scrollbar-layer") : null;
    let hovered = {};
    if (onLayer) {
      const track = target.closest(".overlay-scrollbar");
      const axis = track?.dataset.axis;
      const state = axis ? scrollbarOverlay.states[axis] : null;
      if (state?.target && track.classList.contains("is-visible")) hovered[axis] = state.target;
    } else {
      hovered = findScrollbarHoverTargets(event);
    }
    for (const axis of SCROLLBAR_AXES) {
      const state = scrollbarOverlay.states[axis];
      if (state.drag) continue;
      const element = hovered[axis];
      if (element) {
        clearScrollbarTimer(state);
        if (state.target !== element) state.lastScrollAt = 0;
        state.pointerInZone = true;
        if (!openScrollbarAxis(axis, element)) {
          state.pointerInZone = false;
          markScrollbarHovered(axis, false);
          continue;
        }
        markScrollbarHovered(axis, true);
      } else if (state.pointerInZone) {
        state.pointerInZone = false;
        markScrollbarHovered(axis, false);
        if (state.target) {
          const now = performance.now();
          const remaining = state.lastScrollAt
            ? Math.max(SCROLLBAR_FADE_MS, SCROLLBAR_HOLD_MS - (now - state.lastScrollAt))
            : SCROLLBAR_FADE_MS;
          scheduleScrollbarHide(axis, remaining);
        }
      }
    }
  }

  function handleScrollbarPointerGone() {
    scrollbarOverlay.pointer.x = -1;
    scrollbarOverlay.pointer.y = -1;
    for (const axis of SCROLLBAR_AXES) {
      const state = scrollbarOverlay.states[axis];
      if (state.drag) continue;
      if (!state.pointerInZone) continue;
      state.pointerInZone = false;
      markScrollbarHovered(axis, false);
      if (state.target) scheduleScrollbarHide(axis, SCROLLBAR_FADE_MS);
    }
  }

  function handleScrollbarWindowBlur() {
    scrollbarOverlay.pointer.x = -1;
    scrollbarOverlay.pointer.y = -1;
    finishScrollbarDrag(null);
    for (const axis of SCROLLBAR_AXES) {
      const state = scrollbarOverlay.states[axis];
      if (!state.pointerInZone) continue;
      state.pointerInZone = false;
      markScrollbarHovered(axis, false);
      if (state.target) scheduleScrollbarHide(axis, SCROLLBAR_FADE_MS);
    }
  }

  function handleScrollbarScroll(event) {
    const element = event.target;
    if (
      !(element instanceof HTMLElement) ||
      element === document.documentElement ||
      element === document.body
    ) {
      return;
    }
    if (scrollbarOverlay.layer && scrollbarOverlay.layer.contains(element)) return;
    const now = performance.now();
    for (const axis of SCROLLBAR_AXES) {
      if (!scrollbarAxisAvailable(element, axis)) continue;
      const state = scrollbarOverlay.states[axis];
      if (state.drag) {
        if (state.target === element) state.lastScrollAt = now;
        continue;
      }
      if (state.pointerInZone && state.target && state.target !== element) continue;
      const wasPointerInZone = state.pointerInZone && state.target === element;
      state.pointerInZone = wasPointerInZone || scrollbarPointerInZone(element, axis);
      if (!openScrollbarAxis(axis, element)) continue;
      state.lastScrollAt = now;
      if (state.pointerInZone) {
        clearScrollbarTimer(state);
        markScrollbarHovered(axis, true);
      } else {
        scheduleScrollbarHide(axis, SCROLLBAR_HOLD_MS);
      }
    }
  }

  function setScrollbarScroll(element, axis, value) {
    if (axis === "y") element.scrollTop = value;
    else element.scrollLeft = value;
  }

  function startScrollbarDrag(event) {
    const track = event.currentTarget;
    const axis = track instanceof HTMLElement ? track.dataset.axis : "";
    const state = scrollbarOverlay.states[axis];
    const geometry = scrollbarOverlay.geometry[axis];
    if (!state || !geometry || !state.target || state.drag) return;
    if (event.pointerType === "mouse" && event.button !== 0) return;
    if (!track.classList.contains("is-visible")) return;
    event.preventDefault();
    event.stopPropagation();
    const coord = axis === "y" ? event.clientY : event.clientX;
    const raw = coord - geometry.trackStart;
    let offset = raw - geometry.thumbPos;
    if (raw < geometry.thumbPos || raw > geometry.thumbPos + geometry.thumbSize) {
      offset = geometry.thumbSize / 2;
      const nextThumb = Math.min(
        geometry.travel,
        Math.max(0, coord - geometry.trackStart - offset)
      );
      setScrollbarScroll(
        state.target,
        axis,
        geometry.travel > 0 ? (nextThumb / geometry.travel) * geometry.maxScroll : 0
      );
    }
    state.drag = { pointerId: event.pointerId, offset };
    state.pointerInZone = true;
    state.lastScrollAt = performance.now();
    clearScrollbarTimer(state);
    track.classList.add("is-hovered", "is-dragging");
    try {
      track.setPointerCapture(event.pointerId);
    } catch (_error) {
      // Capture is best-effort; the window move handler still receives the drag.
    }
  }

  function handleScrollbarDragMove(event) {
    let dragging = false;
    for (const axis of SCROLLBAR_AXES) {
      const state = scrollbarOverlay.states[axis];
      const drag = state.drag;
      if (!drag || drag.pointerId !== event.pointerId) continue;
      const geometry = scrollbarOverlay.geometry[axis];
      if (!geometry || !state.target) continue;
      const coord = axis === "y" ? event.clientY : event.clientX;
      const thumbPos = Math.min(
        geometry.travel,
        Math.max(0, coord - geometry.trackStart - drag.offset)
      );
      state.lastScrollAt = performance.now();
      setScrollbarScroll(
        state.target,
        axis,
        geometry.travel > 0 ? (thumbPos / geometry.travel) * geometry.maxScroll : 0
      );
      dragging = true;
    }
    if (dragging && event.cancelable) event.preventDefault();
  }

  function handleScrollbarTrackWheel(event) {
    const track = event.currentTarget;
    const axis = track instanceof HTMLElement ? track.dataset.axis : "";
    const state = scrollbarOverlay.states[axis];
    if (!state?.target) return;
    const rawDelta = axis === "y" ? event.deltaY || event.deltaX : event.deltaX || event.deltaY;
    if (!rawDelta) return;
    event.preventDefault();
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? state.target.clientHeight : 1;
    const current = axis === "y" ? state.target.scrollTop : state.target.scrollLeft;
    state.lastScrollAt = performance.now();
    setScrollbarScroll(state.target, axis, current + rawDelta * unit);
  }

  function finishScrollbarDrag(event) {
    for (const axis of SCROLLBAR_AXES) {
      const state = scrollbarOverlay.states[axis];
      const drag = state.drag;
      if (!drag) continue;
      if (event && event.pointerId !== undefined && event.pointerId !== drag.pointerId) continue;
      const track = scrollbarOverlay.tracks[axis];
      state.drag = null;
      track.classList.remove("is-dragging");
      if (
        event &&
        typeof event.pointerId === "number" &&
        track.hasPointerCapture &&
        track.hasPointerCapture(event.pointerId)
      ) {
        try {
          track.releasePointerCapture(event.pointerId);
        } catch (_error) {
          // Ignore an already released capture.
        }
      }
      if (
        event &&
        typeof event.clientX === "number" &&
        Number.isFinite(event.clientX) &&
        typeof event.clientY === "number" &&
        Number.isFinite(event.clientY)
      ) {
        scrollbarOverlay.pointer.x = event.clientX;
        scrollbarOverlay.pointer.y = event.clientY;
      }
      const cancelled = !event || event.type === "pointercancel";
      const inZone = !cancelled && state.target ? scrollbarPointerInZone(state.target, axis) : false;
      state.pointerInZone = inZone;
      state.lastScrollAt = 0;
      markScrollbarHovered(axis, inZone);
      if (inZone) clearScrollbarTimer(state);
      else scheduleScrollbarHide(axis, 240);
    }
  }

  function initOverlayScrollbars() {
    if (scrollbarOverlay.layer) return;
    ensureScrollbarLayer();
    document.addEventListener("scroll", handleScrollbarScroll, { capture: true, passive: true });
    document.addEventListener("pointermove", handleScrollbarPointerMove, { passive: true });
    window.addEventListener("pointermove", handleScrollbarDragMove, { passive: false });
    window.addEventListener("pointerup", finishScrollbarDrag);
    window.addEventListener("pointercancel", finishScrollbarDrag);
    document.documentElement.addEventListener("pointerleave", handleScrollbarPointerGone);
    window.addEventListener("blur", handleScrollbarWindowBlur);
  }

  /* ─────────────────────────  Boot  ───────────────────────── */

  renderEditor();
  setContextTab("outline");
  setLibraryWidth(state.libraryWidth);
  setLibraryVisible(true);
  initAppPages();
  initOverlayScrollbars();
  const initialView = location.hash.replace(/^#/, "");
  if (PAGE_NAMES.includes(initialView)) setView(initialView, { updateHash: false });
  else if (NAV_MODAL_NAMES.includes(initialView)) openAppModal(initialView);
  else if (initialView === "review") {
    try {
      history.replaceState(null, "", `${location.pathname}${location.search}`);
    } catch (_error) {
      // Static previews may disallow history updates; the view stays on the editor regardless.
    }
  }
  updateActiveHeadingFromScroll();
})();
