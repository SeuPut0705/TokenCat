import type { ActivityState, CatMood, Language } from "./types";

const ko = {
  "app.dashboard": "대시보드",
  "app.settings": "설정",
  "app.expand": "대시보드로 펼치기",
  "app.collapse": "트레이 플라이아웃으로 접기",
  "app.minimize": "최소화",
  "app.hide": "트레이로 숨기기",
  "app.theme.toDark": "다크 테마로 전환",
  "app.theme.toLight": "라이트 테마로 전환",
  "app.language": "언어",
  "app.demo": "데모",
  "widget.open": "TokenCat 열기 · 끌어서 옮기기",
  "app.demoHint": "데모 데이터 · 고양이를 누르면 기분이 바뀌어요",

  "mood.sleeping": "자는 중",
  "mood.idle": "쉬는 중",
  "mood.working": "작업 중",
  "mood.hyper": "전력 질주",
  "mood.waiting": "입력 대기",
  "mood.alert": "오류 발생",
  "moodLine.sleeping": "열린 AI 세션이 없어요",
  "moodLine.idle": "세션 {n}개가 열려 있어요",
  "moodLine.working": "세션 {n}개가 일하는 중",
  "moodLine.hyper": "세션 {n}개가 한꺼번에 달리는 중",
  "moodLine.waiting": "세션이 내 답을 기다려요",
  "moodLine.alert": "세션에서 오류가 났어요",

  "stat.active": "활성 세션",
  "stat.tokens": "오늘 토큰",
  "stat.speed": "측정 속도",
  "stat.cost": "추정 비용",
  "stat.activeHint": "{n}개 작업 중",
  "stat.speedHint": "실측값만 합산",
  "stat.speedNone": "실측 없음",
  "stat.costHint": "공시가 기준",
  "stat.costNone": "가격 정보 없음",
  "stat.tokensHint": "캐시 포함",

  "feed.title": "실시간 세션",
  "feed.empty": "지금은 조용해요",
  "feed.emptyHint": "AI 에이전트가 일을 시작하면 여기에 나타나요.",
  "feed.emptyFilter": "이 필터에 맞는 세션이 없어요",
  "feed.osLabel": "{app} · AI 작업 중",
  "feed.unmeasured": "실측 속도가 없어 표시하지 않아요",
  "feed.osUnknown": "OS 감지는 연결만 알 수 있어 토큰·속도를 지어내지 않아요",

  "state.working": "작업 중",
  "state.thinking": "생각 중",
  "state.waiting": "입력 대기",
  "state.idle": "유휴",
  "state.done": "완료",
  "state.error": "오류",

  "source.log_parser": "에이전트 로그",
  "source.otlp": "OTLP 스트림",
  "source.local_event_push": "/v1/events 푸시",
  "source.momo_adapter": "Momo 어댑터",
  "source.os_network_detector": "OS 연결 감지",

  "filter.all": "전체",
  "filter.working": "작업 중",
  "filter.agents": "에이전트",
  "filter.os": "OS 감지",
  "filter.momo": "Momo",

  "table.session": "세션",
  "table.source": "소스",
  "table.state": "상태",
  "table.speed": "속도",
  "table.tokens": "토큰",
  "table.cost": "비용",
  "detail.process": "프로세스",
  "detail.workspace": "작업 경로",
  "detail.endpoint": "LLM 호스트",
  "detail.environment": "환경",
  "detail.native": "이 컴퓨터",
  "detail.started": "시작",
  "detail.lastActivity": "마지막 활동",
  "detail.window": "측정 구간",
  "detail.sources": "관측 소스",

  "tokens.title": "토큰 구성",
  "tokens.scope": "표시 중인 세션 합계",
  "tokens.input": "입력",
  "tokens.output": "출력",
  "tokens.cacheRead": "캐시 읽기",
  "tokens.cacheWrite": "캐시 쓰기",
  "tokens.reasoning": "추론",
  "tokens.reasoningNote": "출력에 포함",
  "tokens.none": "토큰을 보고한 세션이 아직 없어요",

  "update.available": "{version} 업데이트 준비 완료",
  "update.apply": "업데이트 및 재시작",
  "update.downloading": "내려받는 중…",
  "update.installing": "설치하는 중…",
  "update.restarting": "다시 시작하는 중…",
  "update.failed": "업데이트하지 못했어요",
  "update.check": "업데이트 확인",
  "update.checking": "확인하는 중…",
  "update.upToDate": "최신 버전이에요",
  "update.found": "{version} 업데이트가 있어요",
  "update.checkFailed": "업데이트를 확인하지 못했어요",
  "update.lastChecked": "마지막 확인",
  "update.never": "아직 확인하지 않았어요",
  "update.current": "현재 버전",
  "update.demo": "데모에서는 실제로 업데이트하지 않아요",



  "settings.language": "언어",
  "settings.appearance": "화면",
  "settings.character": "캐릭터",
  "settings.characterHint": "고르면 바로 바뀌어요.",
  "settings.autoNote": "나머지는 TokenCat이 알아서 해요. AI 세션은 자동으로 찾아서 보여줘요.",
  "skin.snow": "스노우",
  "skin.snowHint": "흰 고양이",
  "skin.cheese": "치즈",
  "skin.cheeseHint": "치즈태비",
  "skin.tuxedo": "턱시도",
  "skin.tuxedoHint": "검정 턱시도",
  "skin.calico": "삼색이",
  "skin.calicoHint": "칼리코",
  "auto.ok": "AI 세션 자동 감지 중",
  "auto.bad": "일부 감지가 멈췄어요",
  "auto.starting": "감지를 시작하는 중…",
  "settings.theme": "테마",
  "settings.theme.system": "시스템",
  "settings.theme.light": "라이트",
  "settings.theme.dark": "다크",
  "settings.autoUpdate": "업데이트 자동 확인",
  "settings.autoUpdateHint": "새 버전이 나오면 배너로 알려줘요.",
  "settings.updates": "업데이트",
  "settings.saved": "저장했어요",
  "settings.saveFailed": "저장하지 못했어요",

  "hub.down": "허브를 시작하지 못했어요",
  "hub.downHint": "다른 TokenCat이 이미 실행 중일 수 있어요. 그쪽을 종료한 뒤 다시 열어 주세요.",
  "hub.starting": "허브를 시작하는 중…",

  "time.now": "방금",
  "time.seconds": "{n}초 전",
  "time.minutes": "{n}분 전",
  "time.hours": "{n}시간 전",
  "time.days": "{n}일 전",
} as const;

export type MessageKey = keyof typeof ko;

const en: Record<MessageKey, string> = {
  "app.dashboard": "Dashboard",
  "app.settings": "Settings",
  "app.expand": "Expand to dashboard",
  "app.collapse": "Collapse to tray flyout",
  "app.minimize": "Minimize",
  "app.hide": "Hide to tray",
  "app.theme.toDark": "Switch to dark theme",
  "app.theme.toLight": "Switch to light theme",
  "app.language": "Language",
  "app.demo": "Demo",
  "app.demoHint": "Demo data · click the cat to change its mood",
  "widget.open": "Open TokenCat · drag to move",

  "mood.sleeping": "Sleeping",
  "mood.idle": "Idle",
  "mood.working": "Working",
  "mood.hyper": "Full sprint",
  "mood.waiting": "Waiting on you",
  "mood.alert": "Something broke",
  "moodLine.sleeping": "No AI sessions are open",
  "moodLine.idle": "{n} sessions open, none busy",
  "moodLine.working": "{n} sessions at work",
  "moodLine.hyper": "{n} sessions running at once",
  "moodLine.waiting": "A session needs your answer",
  "moodLine.alert": "A session hit an error",

  "stat.active": "Active",
  "stat.tokens": "Tokens today",
  "stat.speed": "Measured speed",
  "stat.cost": "Est. cost",
  "stat.activeHint": "{n} working",
  "stat.speedHint": "measured only",
  "stat.speedNone": "nothing measured",
  "stat.costHint": "at list price",
  "stat.costNone": "no known price",
  "stat.tokensHint": "incl. cache",

  "feed.title": "Live sessions",
  "feed.empty": "All quiet for now",
  "feed.emptyHint": "Sessions appear here as soon as an AI agent starts working.",
  "feed.emptyFilter": "No sessions match this filter",
  "feed.osLabel": "{app} · AI working",
  "feed.unmeasured": "No measured speed, so none is shown",
  "feed.osUnknown": "OS detection only sees the connection; tokens and speed are never guessed",

  "state.working": "Working",
  "state.thinking": "Thinking",
  "state.waiting": "Waiting",
  "state.idle": "Idle",
  "state.done": "Done",
  "state.error": "Error",

  "source.log_parser": "Agent logs",
  "source.otlp": "OTLP stream",
  "source.local_event_push": "/v1/events push",
  "source.momo_adapter": "Momo adapter",
  "source.os_network_detector": "OS connection detection",

  "filter.all": "All",
  "filter.working": "Working",
  "filter.agents": "Agents",
  "filter.os": "OS detected",
  "filter.momo": "Momo",

  "table.session": "Session",
  "table.source": "Source",
  "table.state": "State",
  "table.speed": "Speed",
  "table.tokens": "Tokens",
  "table.cost": "Cost",
  "detail.process": "Process",
  "detail.workspace": "Workspace",
  "detail.endpoint": "LLM host",
  "detail.environment": "Environment",
  "detail.native": "This computer",
  "detail.started": "Started",
  "detail.lastActivity": "Last activity",
  "detail.window": "Sample window",
  "detail.sources": "Observed by",

  "tokens.title": "Token breakdown",
  "tokens.scope": "Total of the sessions shown",
  "tokens.input": "Input",
  "tokens.output": "Output",
  "tokens.cacheRead": "Cache read",
  "tokens.cacheWrite": "Cache write",
  "tokens.reasoning": "Reasoning",
  "tokens.reasoningNote": "part of output",
  "tokens.none": "No session has reported tokens yet",

  "update.available": "{version} is ready to install",
  "update.apply": "Update & Restart",
  "update.downloading": "Downloading…",
  "update.installing": "Installing…",
  "update.restarting": "Restarting…",
  "update.failed": "The update did not install",
  "update.check": "Check for updates",
  "update.checking": "Checking…",
  "update.upToDate": "You're on the latest version",
  "update.found": "{version} is available",
  "update.checkFailed": "Could not check for updates",
  "update.lastChecked": "Last checked",
  "update.never": "Not checked yet",
  "update.current": "Current version",
  "update.demo": "The demo does not really update",



  "settings.language": "Language",
  "settings.appearance": "Appearance",
  "settings.character": "Character",
  "settings.characterHint": "Your pick applies right away.",
  "settings.autoNote": "TokenCat takes care of the rest. AI sessions are found and shown automatically.",
  "skin.snow": "Snow",
  "skin.snowHint": "White cat",
  "skin.cheese": "Cheese",
  "skin.cheeseHint": "Orange tabby",
  "skin.tuxedo": "Tuxedo",
  "skin.tuxedoHint": "Black and white",
  "skin.calico": "Calico",
  "skin.calicoHint": "Tricolour",
  "auto.ok": "Detecting AI sessions automatically",
  "auto.bad": "Some detection has stopped",
  "auto.starting": "Starting detection…",
  "settings.theme": "Theme",
  "settings.theme.system": "System",
  "settings.theme.light": "Light",
  "settings.theme.dark": "Dark",
  "settings.autoUpdate": "Check for updates automatically",
  "settings.autoUpdateHint": "A banner appears when a new version is out.",
  "settings.updates": "Updates",
  "settings.saved": "Saved",
  "settings.saveFailed": "Could not save",

  "hub.down": "The hub did not start",
  "hub.downHint": "Another TokenCat may already be running. Quit it, then open this one again.",
  "hub.starting": "Starting the hub…",

  "time.now": "just now",
  "time.seconds": "{n}s ago",
  "time.minutes": "{n}m ago",
  "time.hours": "{n}h ago",
  "time.days": "{n}d ago",
};

const MESSAGES: Record<Language, Record<MessageKey, string>> = { ko, en };

export type Translate = (key: MessageKey, vars?: Record<string, string | number>) => string;

export function translator(language: Language): Translate {
  const table = MESSAGES[language];
  return (key, vars) => {
    const text = table[key];
    if (!vars) return text;
    return text.replace(/\{(\w+)\}/g, (match, name: string) =>
      name in vars ? String(vars[name]) : match,
    );
  };
}

export const moodKey = (mood: CatMood): MessageKey => `mood.${mood}`;
export const moodLineKey = (mood: CatMood): MessageKey => `moodLine.${mood}`;
export const stateKey = (state: ActivityState): MessageKey => `state.${state}`;

/** `3분 전` / `3m ago` for a number of elapsed seconds. */
export function relativeTime(t: Translate, seconds: number | null): string {
  if (seconds == null) return "—";
  if (seconds < 5) return t("time.now");
  if (seconds < 60) return t("time.seconds", { n: seconds });
  if (seconds < 3600) return t("time.minutes", { n: Math.floor(seconds / 60) });
  if (seconds < 86400) return t("time.hours", { n: Math.floor(seconds / 3600) });
  return t("time.days", { n: Math.floor(seconds / 86400) });
}
