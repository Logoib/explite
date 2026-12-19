"""Draws the README's animated pictures: python make.py. NAME.svg is English and NAME-ko.svg Korean. Each also gets
a -still.svg, one frame of it for readers who asked their system for less motion. GitHub runs no scripts in pictures, so all motion is SMIL."""
import re
from html import escape
from pathlib import Path

HERE = Path(__file__).parent
FONT = "'Segoe UI','Malgun Gothic','Apple SD Gothic Neo','Noto Sans KR','Noto Sans CJK KR',sans-serif"
THEMES = [(n, ["#" + c for c in re.findall(r"0x([0-9A-F]{6})", v)])
          for n, v in re.findall(r't\("([^"]+)", \w+, \[([^\]]+)\]', (HERE / "../../src/theme.rs").read_text("utf-8"))]
TITLE, SIDE, BG, FG, TAB, ACCENT, INPUT = THEMES[0][1]
# the group colours of src/groups.rs, in its order
GROUP_COLORS = ["#" + c for c in re.findall(r"0x([0-9A-F]{6})", re.search(r"pub const COLORS[^=]*=\s*\[([^\]]+)\]", (HERE / "../../src/groups.rs").read_text("utf-8")).group(1))]
KOREAN = False
# every Korean text in the pictures; the file names keep the same words, so the queries match the same files
ENGLISH = {
    "내 PC": "This PC", "데이터 (D:)": "Data (D:)", "프로젝트": "Projects", "배관 설계": "Pipe design", "계산서": "Sheets", "도면": "Drawings", "3D 모델": "3D models",
    "배치도": "Layouts", "상세도": "Details", "검토 의견": "Reviews", "현장 사진": "Site photos", "최종본": "Final", "펌프 교체": "Pump swap", "견적": "Quote", "사양서": "Specs",
    "시험 성적서": "Test reports", "납품": "Delivery", "회의록": "Minutes", "사진": "Photos", "탱크 점검": "Tank check", "일정": "Schedule", "점검표": "Checklists", "자료실": "Library",
    "표준": "Standards", "양식": "Forms", "교육": "Training", "보관": "Archive", "1차 점검": "Visit 1", "2차 점검": "Visit 2",
    "배관_평면도.dwg": "pipe_plan.dwg", "배관_단면도.dwg": "pipe_section.dwg", "도면 목록.xlsx": "drawing list.xlsx", "개정 이력.docx": "revisions.docx",
    "견적서_A사.pdf": "quote_A.pdf", "견적서_B사.pdf": "quote_B.pdf", "비교표.xlsx": "compare.xlsx", "사양서.docx": "spec.docx", "용어집.xlsx": "glossary.xlsx", "안내문.pdf": "notice.pdf",
    "현장 전경.jpg": "site.jpg", "펌프실.jpg": "pump room.jpg", "배관_해석_보고서.docx": "pipe_stress_report.docx", "배관 자재표.xlsx": "pipe materials.xlsx", "배관_점검표.pdf": "pipe_checklist.pdf",
    "견적 비교표.xlsx": "quote compare.xlsx", "견적 요청 양식.docx": "quote form.docx", "배관 해석 결과.xlsx": "pipe stress results.xlsx", "배관 해석_초안.docx": "pipe stress_draft.docx",
    "펌프_해석_요약.pdf": "pump_stress_summary.pdf", "회의록.docx": "minutes.docx",
    "배관 해석": "pipe stress", "배관 | 해석": "pipe | stress", "배관 !초안": "pipe !draft", '"배관 해석"': '"pipe stress"',
    "파일 검색": "File search", "폴더": "Folders", "파일 위치 폴더 열기…": "Open file location…", "Enter 열기  ·  Ctrl+Enter 파일 위치  ·  Esc 닫기": "Enter open  ·  Ctrl+Enter file location  ·  Esc close",
    "화면 나누기": "Split view", "1~4칸으로 나눠 폴더를 나란히 봅니다.": "See up to four folders side by side.", "칸마다 탭": "Tabs in every pane", "칸마다 탭을 여러 개 엽니다.": "Each pane has its own tabs.",
    "Ctrl+T 새 탭 · Ctrl+W 닫기": "Ctrl+T opens · Ctrl+W closes", "폴더 트리": "Folder tree", "아래로 스크롤해도 상위 폴더가": "Parent folders stay pinned at", "맨 위에 고정됩니다. Ctrl+B": "the top as you scroll. Ctrl+B",
    "검색어를 조합하고 형식으로 거릅니다.": "Combine words, filter by type.", "Spotlight 검색": "Spotlight search", "다른 프로그램을 쓰다가도 바로 찾습니다.": "Find a file from any program.",
    "아래로 스크롤하면": "Scroll down and", "위쪽 폴더가 가려지지만": "the top rows go away,", "상위 폴더는 맨 위에": "but parent folders", "차례로 쌓여 고정됩니다": "stack up at the top", "다른 폴더로 넘어가면": "Move on to another",
    "고정된 줄도 바뀝니다": "folder and they follow", "고정된 줄을 누르면": "Click a pinned row", "그 폴더로 이동합니다": "to go to that folder",
    "띄어쓰기  =  둘 다 들어간 이름": "space  =  both words", "|  =  하나라도 들어간 이름": "|  =  either word", "!  =  뒤에 쓴 말은 제외": "!  =  without the next word", '" "  =  붙은 문구 그대로': '" "  =  the exact phrase',
    "다른 프로그램": "Another program",
    "explite 둘러보기: 화면 나누기, 칸마다 탭, 폴더 트리, 파일 검색, Spotlight 검색": "explite tour: split view, tabs in every pane, folder tree, file search, Spotlight search",
    "폴더 트리를 스크롤하면 가려진 상위 폴더가 맨 위에 쌓여 고정됩니다": "The folder tree keeps hidden parent folders pinned at the top while it scrolls",
    "검색어 조합: 띄어쓰기는 모두 포함, |는 또는, !는 제외, 따옴표는 붙은 문구": "Search words: a space means both, | either, ! without, quotes an exact phrase",
    "다른 프로그램을 쓰다가 Ctrl+Alt+Space를 누르면 검색창이 뜹니다": "Ctrl+Alt+Space opens the search box over any program",
    f"색상 테마 {len(THEMES)}가지": f"{len(THEMES)} color themes",
    "탭 그룹: 탭을 묶어 이름과 색을 붙이고, 라벨을 누르면 접힙니다": "Tab groups: tabs gathered under a named, colored label that folds with a click",
    "새 탭": "New tab", "탭 복제": "Duplicate tab", "탭 닫기": "Close tab", "새 그룹에 탭 추가": "Add tab to new group", "그룹 이름 지정": "Name this group",
    "그룹에 새 탭": "New tab in group", "그룹 접기": "Collapse group", "클릭": "Click", "그룹 해제": "Ungroup", "그룹 닫기": "Close group",
    "탭을 오른쪽 클릭해": "Right-click a tab", "새 그룹을 만들고": "to start a group", "이름을 붙이고": "Give it a name", "색을 고릅니다": "and pick a color",
    "탭을 더 넣으면": "Tabs you add", "같은 색 밑줄로 묶입니다": "share its color line", "라벨을 누르면 접혀서": "Click the label to fold", "탭 개수만 남습니다": "it down to a tab count",
}


def tr(s):
    """`s` in the picture's language; a path goes folder by folder."""
    if KOREAN or not re.search("[가-힣]", s):
        return s
    return ENGLISH[s] if s in ENGLISH else "\\".join(ENGLISH[x] if re.search("[가-힣]", x) else x for x in s.split("\\"))


DIM, LINE, SEL = "#6B6B6B", "#DCDCDC", "#E4EEF8"


class Pic:
    """Collects elements. `still` None animates; a time in seconds freezes every value at that moment."""

    def __init__(self, w, h, dur, title, still):
        self.w, self.h, self.dur, self.title, self.still, self.out, self.ids = w, h, dur, tr(title), still, [], 0

    def anim(self, attr, keys, step=False):
        """(value now, animation element) for keys [(seconds, number or tuple or text)]."""
        show = lambda v: " ".join(f"{x:g}" for x in v) if isinstance(v, tuple) else f"{v:g}" if isinstance(v, (int, float)) else v
        keys = sorted(keys, key=lambda k: k[0])
        if keys[0][0] > 0:
            keys.insert(0, (0, keys[0][1]))
        if keys[-1][0] < self.dur:
            keys.append((self.dur, keys[-1][1]))
        if self.still is not None:
            return show([v for t, v in keys if t <= self.still][-1]), ""
        times = ";".join(f"{t / self.dur:.4f}".rstrip("0").rstrip(".") for t, _ in keys)
        mode = 'calcMode="discrete"' if step else 'calcMode="spline" keySplines="' + ";".join([".4 0 .2 1"] * (len(keys) - 1)) + '"'
        kind = '<animateTransform attributeName="transform" type="translate"' if attr == "transform" else f'<animate attributeName="{attr}"'
        return show(keys[0][1]), f'{kind} values="{";".join(show(v) for _, v in keys)}" keyTimes="{times}" {mode} dur="{self.dur}s" repeatCount="indefinite"/>'

    def el(self, tag, body="", anims=None, step=False, **at):
        kids = ""
        for k, keys in (anims or {}).items():
            now, a = self.anim(k, keys, step)
            at[k] = f"translate({now})" if k == "transform" else now
            kids += a
        attrs = "".join(f' {k.rstrip("_").replace("_", "-")}="{v}"' for k, v in at.items())
        return f"<{tag}{attrs}>{kids}{body}</{tag}>"

    def add(self, *els):
        self.out += els

    def shown(self, body, spans, fade=0.25, step=False, rise=0):
        """`body`, visible only during the [(from, to)] spans."""
        if step:
            keys = [(0, 0)] if spans[0][0] > 0 else []
            for a, b in spans:
                keys += [(a, 1)] + ([(b, 0)] if b < self.dur else [])
        else:
            keys = []
            for a, b in spans:
                keys += [(max(a - fade, 0), 0 if a > 0 else 1), (a, 1), (b, 1), (min(b + fade, self.dur), 0)]
            keys = [(t, v) for i, (t, v) in enumerate(keys) if i == 0 or t > keys[i - 1][0]]
            if spans[0][0] > 0:
                keys.insert(0, (0, 0))
        g = self.el("g", body, {"opacity": keys}, step)
        if rise and self.still is None:
            a = spans[0][0]
            g = self.el("g", g, {"transform": [(0, (0, rise)), (max(a - fade, 0), (0, rise)), (a + fade, (0, 0))]})
        return g

    def clip(self, body, x, y, w, h, r=0, anims=None):
        self.ids += 1
        rect = self.el("rect", "", anims, **{"x": x, "y": y, "width": w, "height": h, "rx": r})
        self.out.append(f'<clipPath id="c{self.ids}">{rect}</clipPath>')
        return f'<g clip-path="url(#c{self.ids})">{body}</g>'

    def svg(self):
        return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.w} {self.h}" width="{self.w}" height="{self.h}" role="img" font-family="{FONT}">'
                f"<title>{escape(self.title)}</title>" + "\n".join(self.out) + "</svg>\n")


def rect(x, y, w, h, fill, r=0, stroke=None, sw=1, **at):
    s = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ""
    return f'<rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="{r}" fill="{fill}"{s}{"".join(f" {k.replace("_", "-")}={chr(34)}{v}{chr(34)}" for k, v in at.items())}/>'


def text(x, y, s, size=15, fill=FG, weight=400, anchor="start"):
    return f'<text x="{x:g}" y="{y:g}" font-size="{size}" fill="{fill}" font-weight="{weight}" text-anchor="{anchor}" xml:space="preserve">{escape(tr(s))}</text>'


def folder(x, y, k=1.0):
    return (f'<g transform="translate({x:g} {y:g}) scale({k:g})"><path d="M0 2.5A1.5 1.5 0 0 1 1.5 1H6l2 2h8.5A1.5 1.5 0 0 1 18 4.500V14H0z" fill="#E2A32B"/>'
            f'<rect y="5" width="18" height="10" rx="1.500" fill="#FFD35C"/></g>')


KINDS = {"docx": "#2B6CB8", "xlsx": "#2A8A57", "pdf": "#C8402F", "dwg": "#7A5BB0", "pptx": "#CC5B2E"}


def sheet(x, y, name):
    c = KINDS.get(name.rsplit(".")[-1], "#8A8A8A")
    return (f'<g transform="translate({x:g} {y:g})"><path d="M0 1.500A1.500 1.500 0 0 1 1.500 0H9l5 5v11.500H1.500A1.500 1.500 0 0 1 0 15z" fill="#fff" stroke="{c}"/>'
            f'<path d="M3.500 8h7M3.500 11h7" stroke="{c}" stroke-width="1.500"/></g>')


def entry(x, y, name, size=15, fill=FG):
    """One row of a folder view; a name without an extension is a folder."""
    return (sheet(x + 2, y - 13, name) if "." in name else folder(x, y - 13)) + text(x + 26, y, name, size, fill)


def layout_icon(x, y, n, color):
    cut = {1: "", 2: "M9 0V14", 3: "M6 0V14M12 0V14", 4: "M9 0V14M0 7H18"}[n]
    return f'<path transform="translate({x} {y})" d="M0 0H18V14H0z{cut}" fill="none" stroke="{color}" stroke-width="1.500"/>'


def magnifier(x, y, color):
    return f'<path transform="translate({x} {y})" d="M10.500 10.500L15 15M12 6.500A5.500 5.500 0 1 1 1 6.500a5.500 5.500 0 0 1 11 0z" fill="none" stroke="{color}" stroke-width="1.600" stroke-linecap="round"/>'


def stack(depths, first):
    """The rows pinned when `first` is the top row: the rule of src/sticky.rs."""
    def parents(i):
        up, d = [], depths[i] if i < len(depths) else 0
        for j in range(i - 1, -1, -1):
            if j < len(depths) and depths[j] < d:
                d = depths[j]
                up.insert(0, j)
        return up
    pinned, k = [], 0
    while True:
        up = parents(first + k)
        if len(up) <= k:
            return pinned[:k]
        pinned, k = up, k + 1


TREE = [(0, "내 PC"), (1, "데이터 (D:)"), (2, "프로젝트"), (3, "2025"), (3, "2026"), (4, "배관 설계"), (5, "계산서"), (5, "도면"), (5, "3D 모델"),
        (5, "배치도"), (5, "상세도"), (5, "검토 의견"), (5, "현장 사진"), (5, "최종본"), (4, "펌프 교체"), (5, "견적"), (5, "사양서"), (5, "시험 성적서"), (5, "납품"),
        (5, "회의록"), (5, "사진"), (4, "탱크 점검"), (5, "일정"), (5, "점검표"), (2, "자료실"), (3, "표준"), (3, "양식"), (3, "교육"), (3, "사진"), (3, "보관")]


def tree(p, x, y, w, rows, h, stops, size=15, pinned_bg="#FFFFFF", every=0.2):
    """The folder tree, scrolled to row f at each (seconds, f), a row every `every` seconds, with the hidden parents pinned."""
    depths, cell = [d for d, _ in TREE], lambda i, yy: entry(x + 10 + TREE[i][0] * 18, yy + h * 0.68, TREE[i][1], size)
    now, keys, pins = 0, [(0, (0, 0))], [(0, 0)]
    for t, f in stops:
        step = 1 if f > now else -1
        for i in range(abs(f - now)):
            keys += [(t, (0, -now * h)), (t + 0.8 * every, (0, -(now + step) * h))]
            now, t = now + step, t + every
            pins.append((t - 0.6 * every, now))
    keys = [k for i, k in enumerate(keys) if i == 0 or k[0] > keys[i - 1][0]]
    body = p.clip(p.el("g", "".join(cell(i, y + i * h) for i in range(len(TREE))), {"transform": keys}), x, y, w, rows * h)
    # which row each pinned slot shows, and when
    ends = [t for t, _ in pins[1:]] + [p.dur]
    spans, depth = {}, []
    for (a, f), b in zip(pins, ends):
        st = stack(depths, f)
        depth.append((a, len(st) * h))
        for k, i in enumerate(st):
            s = spans.setdefault((k, i), [])
            if s and s[-1][1] == a:
                s[-1] = (s[-1][0], b)
            else:
                s.append((a, b))
    body += p.el("rect", "", {"height": depth}, True, x=x, y=y, width=w, fill=pinned_bg)
    body += "".join(p.shown(cell(i, y + k * h), s, step=True) for (k, i), s in spans.items())
    line = [(t, (0, d)) for t, d in depth]
    return body + p.el("g", p.el("rect", "", {"opacity": [(t, 1 if d else 0) for t, d in depth]}, True, x=x, y=y - 1, width=w, height=1.5, fill="#B8C4D0"), {"transform": line}, True)


def window(w, h, lit=None):
    """Frame and title bar of the explite window."""
    o = [rect(0, 0, w, h, TITLE)]
    o.append(f'<path transform="translate(22 19)" d="M2 0V14M2 3H7M2 9H7M9 1H16V5H9zM9 7H16V11H9z" fill="none" stroke="{ACCENT}" stroke-width="1.500"/>')
    o += [layout_icon(66 + 36 * i, 19, i + 1, FG) for i in range(4)]
    o += [text(w - 232, 32, "?", 18, FG), magnifier(w - 200, 18, FG)]
    o.append(f'<g transform="translate({w - 148} 26)" fill="none" stroke="{FG}"><circle r="3"/><circle r="6.500" stroke-width="3" stroke-dasharray="2.600 2.500"/></g>')
    o.append(f'<path d="M{w - 112} 26h12M{w - 72} 20h11v11h-11zM{w - 32} 20l11 11M{w - 21} 20l-11 11" stroke="{FG}" stroke-width="1.200" fill="none"/>')
    return "".join(o)


PANE_R = 8  # pane_radius() in src/main.rs


def round_tab(w, fill):
    """The open tab of a round-tab theme, `w` wide from x 0 on a strip 38 high: round on top, standing 6 below the
    strip's top as in tab_top(), with Chrome's curved feet flowing into the row below (src/main.rs, paint_tabs)."""
    return (f'<path d="M-8 38A8 8 0 0 0 0 30V38Z" fill="{fill}"/><path d="M{w + 8:g} 38A8 8 0 0 1 {w:g} 30V38Z" fill="{fill}"/>'
            + rect(0, 6, w, 40, fill, 8))  # its lower corners fall below the strip, in the white address row


def pane(tabs, path, items):
    """Contents of one pane with round tabs, drawn from its own corner; the caller crops it. The pane's outline,
    not an accent line, shows which pane is active."""
    o = [rect(0, 0, 900, 900, BG), rect(0, 0, 900, 38, "#EDEDED")]
    x = 8
    for i, t in enumerate(tabs):
        w = 96
        if i == 0:
            o.append(f'<g transform="translate({x} 0)">{round_tab(w, BG)}</g>')
        o.append(text(x + 14, 27, t, 14, FG if i == 0 else DIM))
        x += w
    o.append(text(x + 12, 27, "+", 16, DIM))
    o.append(f'<path d="M24 52l-7 7 7 7M17 59h15M50 52l7 7-7 7M57 59H42M76 66V52M69 59l7-7 7 7" fill="none" stroke="{FG}" stroke-width="1.400"/>')
    o += [rect(98, 46, 900, 27, BG, 0, LINE), text(107, 64, path, 13.5, FG), rect(0, 80, 900, 1, LINE)]
    o += [entry(16, 106 + 27 * i, n, 14.5) for i, n in enumerate(items)]
    return "".join(o)


def keycap(x, y, w, s):
    return rect(x, y + 3, w, 34, "#C9CED6", 7) + rect(x, y, w, 34, "#FFFFFF", 7, "#C9CED6") + text(x + w / 2, y + 22.5, s, 14, "#333333", 600, "middle")


def typed(p, x, y, s, t0, t1, size, every=0.11):
    """`s` typed from t0, then kept until t1."""
    o, s = [], tr(s)
    for i in range(1, len(s) + 1):
        a = t0 + (i - 1) * every
        o.append(p.shown(text(x, y, s[:i] + "▏", size), [(a, t1 if i == len(s) else a + every)], step=True))
    return "".join(o)


def tour(still=None):
    W, H, STEP = 1200, 700, 2.0  # every step the same length, its motion right after the light moves
    n = 5
    p = Pic(W, H, STEP * n, "explite 둘러보기: 화면 나누기, 칸마다 탭, 폴더 트리, 파일 검색, Spotlight 검색", still)
    at = lambda i, d=0.0: STEP * i + d
    frame = [window(W, H), rect(0, 52, 262, H, SIDE)]
    # the lit layout button follows the panes
    for k, spans in ((0, [(0, at(0, 0.45)), (at(4, 1.55), p.dur)]), (1, [(at(0, 0.45), at(0, 1.05))]), (3, [(at(0, 1.05), at(4, 1.55))])):
        frame.append(p.shown(rect(58 + 36 * k, 10, 34, 32, "#CFE2F5", 6) + layout_icon(66 + 36 * k, 19, k + 1, ACCENT), spans, step=True))
    frame.append(tree(p, 8, 62, 246, 21, 30, [(at(2, 0.35), 9), (at(4, 0.1), 0)], 14.5, SIDE, 0.12))
    # panes: 1, then 2, then 4
    X, Y, PW, PH, g = 268, 58, 618, 632, 6
    hw, hh = (PW - g) / 2, (PH - g) / 2
    a, b, z = at(0, 0.45), at(0, 1.05), at(4, 1.45)
    v = lambda one, two, four: [(0, one), (a, one), (a + .4, two), (b, two), (b + .4, four), (z, four), (z + .4, one)]
    panes = [
        (["도면", "계산서"], "D:\\프로젝트\\2026\\배관 설계\\도면", ["배치도", "상세도", "배관_평면도.dwg", "배관_단면도.dwg", "도면 목록.xlsx", "개정 이력.docx"],
         [X] * 3, [Y] * 3, (PW, hw, hw), (PH, PH, hh)),
        (["견적"], "D:\\프로젝트\\2026\\펌프 교체\\견적", ["견적서_A사.pdf", "견적서_B사.pdf", "비교표.xlsx", "사양서.docx"],
         (X + PW, X + hw + g, X + hw + g), [Y] * 3, (0, hw, hw), (PH, PH, hh)),
        (["자료실"], "D:\\자료실", ["표준", "양식", "교육", "용어집.xlsx", "안내문.pdf"], [X] * 3, (Y + PH, Y + PH, Y + hh + g), (PW, hw, hw), (0, 0, hh)),
        (["사진"], "D:\\프로젝트\\2025\\사진", ["1차 점검", "2차 점검", "현장 전경.jpg", "펌프실.jpg"], [X + hw + g] * 3, (Y + PH, Y + PH, Y + hh + g), [hw] * 3, (0, 0, hh)),
    ]
    for i, (tabs, path, items, xs, ys, ws, hs) in enumerate(panes):
        size = {"width": v(*ws), "height": v(*hs)}
        edge = p.el("rect", "", size, fill="none", stroke=ACCENT if i == 0 else LINE, stroke_width=1.5, rx=PANE_R)
        frame.append(p.el("g", p.clip(pane(tabs, path, items), 0, 0, 0, 0, PANE_R, anims=size) + edge, {"transform": v(*zip(xs, ys))}))
    # search panel
    sx = 892
    s0, s1 = at(3, 0.3), at(4, 1.5)
    frame += [rect(sx, 58, 300, 34, "#FFFFFF", 0, LINE), p.shown(text(sx + 12, 80, "파일 검색", 14, DIM), [(0, s0), (s1, p.dur)], step=True),
              typed(p, sx + 12, 80, "배관 !초안", s0, s1, 14.5, 0.08), text(sx + 222, 80, "Aa", 13, DIM), text(sx + 246, 80, "ab", 13, DIM), text(sx + 270, 80, ".*", 13, DIM)]
    for i, c in enumerate(("폴더", "pdf", "docx", "xlsx", "dwg")):
        cx = sx + 2 + i * 59
        chip = lambda f, s, t: rect(cx, 102, 54, 26, f, 13, s) + text(cx + 27, 119.5, c, 13, t, 400, "middle")
        frame.append(chip("#FFFFFF", LINE, DIM))
        if c == "dwg":
            frame.append(p.shown(chip(ACCENT, ACCENT, "#FFFFFF"), [(at(3, 1.3), s1)], step=True))
    hits = ["배관_해석_보고서.docx", "배관_평면도.dwg", "배관_단면도.dwg", "배관 자재표.xlsx", "배관_점검표.pdf"]
    row = lambda names: "".join(entry(sx + 10, 160 + 29 * i, f, 14.5) for i, f in enumerate(names))
    frame += [p.shown(row(hits), [(at(3, 0.85), at(3, 1.3))], step=True), p.shown(row([f for f in hits if f.endswith("dwg")]), [(at(3, 1.3), s1)], step=True),
              rect(sx, 650, 300, 40, ACCENT), text(sx + 150, 675, "파일 위치 폴더 열기…", 14, "#FFFFFF", 400, "middle")]
    # the spotlight
    spots = [(X - 5, 53, PW + 8, 642), (X, Y, 250, 38), (4, 56, 254, 640), (sx - 5, 53, 306, 250), (300, 150, 600, 330)]
    hole = {}
    for j, attr in enumerate(("x", "y", "width", "height")):
        keys = []
        for i, sp in enumerate(spots):
            keys += [(at(i) + (0.35 if i else 0), sp[j]), (at(i + 1), sp[j])]
        keys[-1] = (p.dur - 0.35, spots[-1][j])
        hole[attr] = keys + [(p.dur, spots[0][j])]
    p.add(p.clip("".join(frame), 0, 0, W, H, 14), rect(.5, .5, W - 1, H - 1, "none", 14, "#C4C4C4"))
    p.add(f'<mask id="m">{rect(0, 0, W, H, "#fff")}{p.el("rect", "", hole, rx=8, fill="#000")}</mask>')
    p.add(rect(0, 0, W, H, "#000000", 14, opacity=.56, mask="url(#m)"), p.el("rect", "", hole, rx=8, fill="none", stroke="#6FB4F2", stroke_width=2))
    # step 5: the box over any program
    bx, by, bw = 300, 150, 600
    box = [rect(bx, by, bw, 330, "#FFFFFF", 10), magnifier(bx + 22, by + 23, DIM), rect(bx, by + 62, bw, 1, LINE), rect(bx + 8, by + 72, bw - 16, 46, SEL, 6)]
    for i, (f, d) in enumerate((("견적서_A사.pdf", "D:\\프로젝트\\2026\\펌프 교체\\견적"), ("견적서_B사.pdf", "D:\\프로젝트\\2026\\펌프 교체\\견적"), ("견적 비교표.xlsx", "D:\\프로젝트\\2025"), ("견적 요청 양식.docx", "D:\\자료실\\양식"))):
        box.append(entry(bx + 24, by + 101 + 48 * i, f, 15.5) + text(bx + 236, by + 101 + 48 * i, d, 13, DIM))
    box += [rect(bx, by + 288, bw, 1, LINE), text(bx + 22, by + 314, "Enter 열기  ·  Ctrl+Enter 파일 위치  ·  Esc 닫기", 13, DIM)]
    box = "".join(box) + typed(p, bx + 50, by + 38, "견적", at(4, 0.5), p.dur, 19, 0.15)
    p.add(p.shown(box, [(at(4, 0.3), at(4, 1.7))], 0.2))
    # callouts
    notes = [("화면 나누기", ["1~4칸으로 나눠 폴더를 나란히 봅니다.", "Alt+1 ~ Alt+4"], 890, 230), ("칸마다 탭", ["칸마다 탭을 여러 개 엽니다.", "Ctrl+T 새 탭 · Ctrl+W 닫기"], 290, 118),
             ("폴더 트리", ["아래로 스크롤해도 상위 폴더가", "맨 위에 고정됩니다. Ctrl+B"], 282, 150), ("파일 검색", ["검색어를 조합하고 형식으로 거릅니다.", "Ctrl+Shift+F"], 570, 110),
             ("Spotlight 검색", ["다른 프로그램을 쓰다가도 바로 찾습니다.", "Ctrl+Alt+Space"], 430, 502)]
    for i, (t, lines, x, y) in enumerate(notes):
        w, h = 306, 168
        c = [rect(x, y + 4, w, h, "#000000", 10, opacity=.18), rect(x, y, w, h, "#FFFFFF", 10), rect(x + 20, y + 18, 50, 25, "#DCE9F6", 5), text(x + 45, y + 35.5, f"{i + 1} / {n}", 13.5, ACCENT, 600, "middle"),
             text(x + 20, y + 76, t, 20, "#1F1F1F", 700), text(x + 20, y + 103, lines[0], 15, "#4A4A4A"), text(x + 20, y + 125, lines[1], 15, "#4A4A4A")]
        c += [f'<circle cx="{x + w / 2 + (j - 2) * 13:g}" cy="{y + 148}" r="{3.8 if j == i else 2.8}" fill="{ACCENT if j == i else "#CCCCCC"}"/>' for j in range(n)]
        p.add(p.shown("".join(c), [(at(i, 0.3) if i else 0.0, at(i + 1, -0.35 if i == n - 1 else -0.1))], 0.2, rise=10 if i else 0))
    return p.svg()


CARD_W, CARD_H = 640, 400


def card(dur, title, still, fill="#F8F8F8"):
    p = Pic(CARD_W, CARD_H, dur, title, still)
    p.add(rect(.5, .5, CARD_W - 1, CARD_H - 1, fill, 12, "#C4C4C4"))
    return p


def tree_card(still=None):
    p = card(13, "폴더 트리를 스크롤하면 가려진 상위 폴더가 맨 위에 쌓여 고정됩니다", still)
    p.add(rect(20, 20, 350, 360, "#FFFFFF", 8, LINE))
    p.add(tree(p, 24, 24, 342, 11, 32, [(1.2, 7), (5.2, 14), (9.4, 0)], 16, "#EEF4FA"))
    p.add(rect(362, 30, 4, 340, "#EEEEEE", 2), p.el("rect", "", {"y": [(1.2, 30), (2.6, 110), (5.2, 110), (6.6, 190), (9.4, 190), (12.2, 30)]}, x=362, width=4, height=130, rx=2, fill="#A9A9A9"))
    for a, b, one, two in ((0, 2.4, "아래로 스크롤하면", "위쪽 폴더가 가려지지만"), (2.6, 6.4, "상위 폴더는 맨 위에", "차례로 쌓여 고정됩니다"), (6.6, 9.2, "다른 폴더로 넘어가면", "고정된 줄도 바뀝니다"), (9.4, 12.8, "고정된 줄을 누르면", "그 폴더로 이동합니다")):
        p.add(p.shown(text(394, 196, one, 19, "#1F1F1F", 700) + text(394, 224, two, 19, "#1F1F1F", 700), [(a, b)], 0.1))
    return p.svg()


FILES = ["배관_해석_보고서.docx", "배관 해석 결과.xlsx", "배관_평면도.dwg", "배관 해석_초안.docx", "펌프_해석_요약.pdf", "회의록.docx"]
QUERIES = [("배관 해석", "띄어쓰기  =  둘 다 들어간 이름", lambda f: "배관" in f and "해석" in f), ("배관 | 해석", "|  =  하나라도 들어간 이름", lambda f: "배관" in f or "해석" in f),
           ("배관 !초안", "!  =  뒤에 쓴 말은 제외", lambda f: "배관" in f and "초안" not in f), ('"배관 해석"', '" "  =  붙은 문구 그대로', lambda f: "배관 해석" in f)]


def search_card(still=None):
    each = 3.6
    p = card(each * len(QUERIES), "검색어 조합: 띄어쓰기는 모두 포함, |는 또는, !는 제외, 따옴표는 붙은 문구", still)
    p.add(rect(24, 24, 592, 50, "#FFFFFF", 8, ACCENT, 1.5), magnifier(42, 41, DIM))
    for q, (s, why, ok) in enumerate(QUERIES):
        a, b = q * each, (q + 1) * each
        t = a + 0.3 + len(tr(s)) * 0.11
        p.add(typed(p, 72, 56, s, a + 0.3 if q or still is None else 0, b, 20))
        p.add(p.shown(rect(24, 88, 592, 36, "#DCE9F6", 8) + text(40, 112, why, 16.5, ACCENT, 700), [(t, b)], step=True))
        for i, f in enumerate(FILES):
            row = entry(44, 158 + 39 * i, f, 17)
            hit = rect(24, 133 + 39 * i, 592, 36, "#FFFFFF", 6, "#BBD4EC") + row
            p.add(p.shown(hit if ok(f) else f'<g opacity=".28">{row}</g>', [(t, b)], step=True))
        p.add(p.shown("".join(entry(44, 158 + 39 * i, f, 17) for i, f in enumerate(FILES)), [(a, t)], step=True))
    return p.svg()


def anywhere_card(still=None):
    p = card(8, "다른 프로그램을 쓰다가 Ctrl+Alt+Space를 누르면 검색창이 뜹니다", still, "#E9EDF2")
    p.add(rect(60, 34, 520, 340, "#FFFFFF", 6, "#D5DAE1"), rect(60, 34, 520, 30, "#3F6FA8", 6), rect(60, 52, 520, 12, "#3F6FA8"), text(76, 54, "다른 프로그램", 13.5, "#FFFFFF", 600))
    p.add(*[rect(92, 92 + 24 * i, w, 9, "#E3E7EC", 4) for i, w in enumerate((300, 430, 410, 440, 260, 420, 435, 390, 240))])
    press = [(0.9, 2.2)]
    for x, w, s, d in ((196, 62, "Ctrl", 0), (268, 56, "Alt", .18), (334, 112, "Space", .36)):
        p.add(p.el("g", keycap(x, 318, w, s), {"transform": [(press[0][0] + d, (0, 0)), (press[0][0] + d + .12, (0, 3)), (2.0, (0, 3)), (2.15, (0, 0))]}))
    o = [rect(94, 94, 452, 190, "#000000", 10, opacity=.16), rect(94, 90, 452, 190, "#FFFFFF", 10, "#B9C3CE"), magnifier(112, 109, DIM), rect(94, 142, 452, 1, LINE), rect(101, 149, 438, 38, SEL, 6)]
    for i, (f, d) in enumerate((("견적서_A사.pdf", "펌프 교체\\견적"), ("견적서_B사.pdf", "펌프 교체\\견적"), ("견적 비교표.xlsx", "프로젝트\\2025"))):
        o.append(p.shown(entry(114, 174 + 41 * i, f, 16) + text(530, 174 + 41 * i, d, 13.5, DIM, 400, "end"), [(3.3, 8)], 0.15))
    p.add(p.shown("".join(o) + typed(p, 138, 124, "견적", 2.6, 8, 19, 0.25), [(1.9, 7.3)], 0.25))
    return p.svg()


def theme_card(still=None):
    each, fade = 0.8, 0.25
    p = card(each * len(THEMES), f"색상 테마 {len(THEMES)}가지", still)
    per = lambda f: [k for n, (name, c) in enumerate(THEMES) for k in ((n * each, f(name, c)), ((n + 1) * each - fade, f(name, c)))] + [(p.dur, f(*THEMES[0]))]
    col = lambda i: per(lambda _, c: c[i])
    # round tabs and pane corners, except under Neo-Brutalism, which keeps them square (round_ui in src/main.rs)
    shape = lambda round_, square=0: per(lambda name, _: square if name == "Neo-Brutalism" else round_)
    box = lambda x, y, w, h, i, r=0: p.el("rect", "", {"fill": col(i)}, x=x, y=y, width=w, height=h, rx=r)
    o = [box(20, 20, 600, 312, 0), box(20, 62, 150, 270, 1)]
    for px, sh in ((178, 7), (400, 3)):
        # Neo-Brutalism boxes each pane in black and casts a hard shadow, longer from the active one (paint_main in src/main.rs)
        o.append(p.el("rect", "", {"opacity": shape(0, 1)}, x=px - 2 + sh, y=60 + sh, width=216, height=266, fill="#000000"))
        q = [box(px, 62, 212, 262, 2), box(px, 62, 212, 30, 4)]
        # the open tab: round on top, standing below the strip's top, with curved feet; or a plain square
        q.append(p.el("rect", "", {"fill": col(2), "rx": shape(6), "y": shape(66, 62)}, x=px + 6, width=74, height=60))
        feet = f"M{px} 92A6 6 0 0 0 {px + 6} 86V92ZM{px + 86} 92A6 6 0 0 1 {px + 80} 86V92Z"
        q.append(p.el("path", "", {"fill": col(2), "opacity": shape(1)}, d=feet))
        q.append(box(px + 10, 100, 192, 22, 6))
        q += [folder(px + 14, 136 + 30 * i) + p.el("rect", "", {"fill": col(3)}, x=px + 42, y=140 + 30 * i, width=w, height=8, rx=4, opacity=.75) for i, w in enumerate((92, 120, 70, 104, 84))]
        o.append(p.clip("".join(q), px, 62, 212, 262, 0, anims={"rx": shape(6)}))
        o.append(p.el("rect", "", {"opacity": shape(0, 1)}, x=px - 1, y=61, width=214, height=264, fill="none", stroke="#000000", stroke_width=2))
    o += [box(34, 32, 22, 18, 5, 4)]
    o += [p.el("rect", "", {"fill": col(3)}, x=66 + 30 * i, y=33, width=20, height=16, rx=3, opacity=.45) for i in range(4)]
    o += [folder(34 + 14 * (i % 3), 78 + 30 * i, .9) + p.el("rect", "", {"fill": col(3)}, x=58 + 14 * (i % 3), y=82 + 30 * i, width=62, height=8, rx=4, opacity=.6) for i in range(8)]
    p.add(p.clip("".join(o), 20, 20, 600, 312, 8), rect(20, 20, 600, 312, "none", 8, "#B5B5B5"))
    # each name changes halfway through the colors' change, not after it
    for i, (name, _) in enumerate(THEMES):
        spans = [(max(i * each - fade / 2, 0), (i + 1) * each - fade / 2)] + ([(p.dur - fade / 2, p.dur)] if i == 0 else [])
        p.add(p.shown(text(320, 368, name, 19, "#1F1F1F", 700, "middle"), spans, step=True))
    return p.svg()


def width(s, size):
    """About how wide `s` sets at `size` in the picture's language."""
    return sum(size * (1.0 if "가" <= ch <= "힣" else 0.3 if ch == " " else 0.56) for ch in tr(s))


def groups_card(still=None):
    """A group made from a tab's menu, named and colored on its card, grown, folded down to a count and opened again,
    drawn the way src/main.rs paints the strip with round tabs."""
    p = card(15, "탭 그룹: 탭을 묶어 이름과 색을 붙이고, 라벨을 누르면 접힙니다", still)
    tabs, name = ["도면", "계산서", "배치도", "견적", "사양서"], "배관 설계"
    grey, blue = GROUP_COLORS[0], GROUP_COLORS[1]
    TW, X0 = 88, 8
    cw = width(name, 13.5) + 28
    cwf = cw + 16  # a folded label adds the count badge
    S0, S1, S2 = ([X0 + lead + TW * i for i in range(5)] for lead in (0, 28, cw))
    S5 = [X0 + cw] * 3 + [X0 + cwf, X0 + cwf + TW]
    plan = [(0, S0), (2.3, S1), (4.0, S2), (9.6, S5), (12.6, S2), (13.8, S0)]
    lift = {1: (6.6, 7.3), 2: (7.8, 8.5)}

    def moves(i):
        keys = []
        for k, (t, s) in enumerate(plan):
            keys += [(t, (s[i], 0))] if k == 0 else [(t, (plan[k - 1][1][i], 0)), (t + 0.3, (s[i], 0))]
        if i in lift:
            a, b = lift[i]
            keys += [(a, (S2[i], 0)), (a + 0.2, (S2[i], -4)), (b - 0.2, (S2[i], -4)), (b, (S2[i], 0))]
        return keys

    o = []
    # the pane: the open tab's folder below the strip; folding the open tab's group opens 견적
    one = [(0, 9.6), (12.6, p.dur)]
    o.append(p.shown(pane([], "D:\\프로젝트\\2026\\배관 설계\\도면", ["배치도", "상세도", "배관_평면도.dwg", "배관_단면도.dwg", "도면 목록.xlsx"]), one, step=True))
    o.append(p.shown(pane([], "D:\\프로젝트\\2026\\펌프 교체\\견적", ["견적서_A사.pdf", "견적서_B사.pdf", "비교표.xlsx", "사양서.docx"]), [(9.6, 12.6)], step=True))
    o.append(rect(0, 0, 600, 38, "#EDEDED"))
    # an open group is underlined in its color from its label to its last tab; drawn first, so the round
    # open tab and its feet break the line as they do on screen
    color = {"fill": [(0, grey), (4.6, grey), (4.8, blue), (13.9, blue), (14.2, grey)]}
    end = lambda s, k: s[k] + TW - 2 - (X0 + 6)
    line = {**color, "width": [(2.3, end(S1, 0)), (4.0, end(S1, 0)), (4.3, end(S2, 0)), (7.1, end(S2, 0)), (7.3, end(S2, 1)), (8.3, end(S2, 1)), (8.5, end(S2, 2))]}
    o.append(p.shown(p.el("rect", "", line, x=X0 + 6, y=36, height=2), [(2.3, 9.6), (12.75, 13.8)], 0.2))
    for i, t in enumerate(tabs):
        cur = one if i == 0 else [(9.6, 12.6)] if i == 3 else []
        rest = [(0, p.dur)] if not cur else [(9.6, 12.6)] if i == 0 else [(0, 9.6), (12.6, p.dur)]
        body = p.shown(rect(TW - 1, 14, 1, 16, LINE) + text(14, 26.5, t, 13.5, DIM), rest, step=True)
        if cur:
            body += p.shown(f'<g transform="translate(2 0)">{round_tab(TW - 4, BG)}</g>' + text(14, 26.5, t, 13.5, FG), cur, step=True)
        if i < 3:
            body = p.shown(body, [(0, 9.6), (12.75, p.dur)], 0.2)
        o.append(p.el("g", body, {"transform": moves(i)}))
    plus = [(0, X0 + 5 * TW + 12), (2.3, X0 + 5 * TW + 12), (2.6, X0 + 28 + 5 * TW + 12), (4.0, X0 + 28 + 5 * TW + 12), (4.3, X0 + cw + 5 * TW + 12),
            (9.6, X0 + cw + 5 * TW + 12), (9.9, X0 + cwf + 2 * TW + 12), (12.6, X0 + cwf + 2 * TW + 12), (12.9, X0 + cw + 5 * TW + 12),
            (13.8, X0 + cw + 5 * TW + 12), (14.1, X0 + 5 * TW + 12)]
    o.append(p.el("g", text(0, 27, "+", 16, DIM), {"transform": [(t, (x, 0)) for t, x in plus]}))
    # the label: a dot while it has no name, then a pill in the group's color; folded, it counts its tabs.
    # It sits mid-way between the round tabs' top and the strip's foot, as in paint_tabs
    o.append(p.shown(rect(X0 + 8, 16, 12, 12, grey, 6), [(2.3, 4.0)], 0.15))
    pill = p.el("rect", "", {**color, "width": [(4.0, cw - 12), (9.6, cw - 12), (9.9, cwf - 12), (12.6, cwf - 12), (12.9, cw - 12)]}, x=X0 + 6, y=11, height=22, rx=11)
    badge = rect(X0 + cwf - 25, 14, 16, 16, "#FFFFFF", 8) + text(X0 + cwf - 17, 26.5, "3", 12, blue, 700, "middle")
    o.append(p.shown(pill + text(X0 + 15, 26.5, name, 13.5, "#FFFFFF", 600) + p.shown(badge, [(9.75, 12.6)], 0.15), [(4.0, 13.8)], 0.2))
    # the tab's menu
    mx, my = X0 + 20, 30
    menu = [rect(mx, my + 4, 236, 132, "#000000", 6, opacity=.14), rect(mx, my, 236, 132, "#FFFFFF", 6, LINE)]
    for k, (s, key) in enumerate((("새 탭", "Ctrl+T"), ("탭 복제", ""), ("탭 닫기", "Ctrl+W"))):
        menu += [text(mx + 16, my + 26 + 28 * k, s, 13.5), text(mx + 222, my + 26 + 28 * k, key, 12.5, DIM, 400, "end")]
    menu += [rect(mx + 8, my + 92, 220, 1, LINE), p.shown(rect(mx + 4, my + 99, 228, 28, SEL, 4), [(1.5, 2.3)], step=True), text(mx + 16, my + 118, "새 그룹에 탭 추가", 13.5)]
    o.append(p.shown("".join(menu), [(1.0, 2.3)], 0.15))
    # the group's card: its name, its color, its actions
    cx, cy = X0 + 2, 44
    c = [rect(cx, cy + 4, 262, 204, "#000000", 6, opacity=.14), rect(cx, cy, 262, 204, BG, 6, LINE), rect(cx + 12, cy + 12, 238, 32, "#FFFFFF", 16, ACCENT, 1.5)]
    c += [p.shown(text(cx + 26, cy + 33, "그룹 이름 지정", 14, DIM), [(2.5, 3.0)], step=True), typed(p, cx + 26, cy + 33, name, 3.0, 6.2, 14, 0.16)]
    for i, col in enumerate(GROUP_COLORS):
        x, y = cx + 23 + i * 27, cy + 64
        c.append(f'<circle cx="{x:g}" cy="{y}" r="8" fill="{col}"/>')
        if col in (grey, blue):
            ring = f'<circle cx="{x:g}" cy="{y}" r="10" fill="{col}"/><circle cx="{x:g}" cy="{y}" r="8" fill="{BG}"/><circle cx="{x:g}" cy="{y}" r="6" fill="{col}"/>'
            c.append(p.shown(ring, [(2.5, 4.6)] if col == grey else [(4.6, 6.2)], step=True))
    c += [rect(cx, cy + 84, 262, 1, LINE), text(cx + 20, cy + 108, "그룹에 새 탭", 13.5), text(cx + 20, cy + 134, "그룹 접기", 13.5), text(cx + 248, cy + 134, "클릭", 12.5, DIM, 400, "end"),
          rect(cx, cy + 146, 262, 1, LINE), text(cx + 20, cy + 170, "그룹 해제", 13.5), text(cx + 20, cy + 194, "그룹 닫기", 13.5)]
    o.append(p.shown("".join(c), [(2.5, 6.2)], 0.2))
    p.add(p.clip(f'<g transform="translate(20 20)">{"".join(o)}</g>', 20, 20, 600, 260, 8), rect(20, 20, 600, 260, "none", 8, "#C4C4C4"))
    for a, b, one_, two in ((0, 2.3, "탭을 오른쪽 클릭해", "새 그룹을 만들고"), (2.3, 6.2, "이름을 붙이고", "색을 고릅니다"), (6.2, 9.4, "탭을 더 넣으면", "같은 색 밑줄로 묶입니다"), (9.4, p.dur, "라벨을 누르면 접혀서", "탭 개수만 남습니다")):
        p.add(p.shown(text(40, 326, one_, 19, "#1F1F1F", 700) + text(40, 356, two, 19, "#1F1F1F", 700), [(a, b)], 0.1))
    return p.svg()


def logo():
    """The app icon, the shapes of Theme::logo in src/theme.rs."""
    mix = lambda a, b, t: "#" + "".join(f"{round(int(a[i:i+2], 16) * (1 - t) + int(b[i:i+2], 16) * t):02X}" for i in (1, 3, 5))
    back, ring, paper, line = mix(ACCENT, "#000000", .25), mix(ACCENT, "#FFFFFF", .45), mix("#FFFFFF", ACCENT, .08), mix("#FFFFFF", "#202020", .55)
    r = lambda x0, y0, x1, y1, rad, c: rect(x0, y0, x1 - x0, y1 - y0, c, rad)
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="128" height="128" role="img"><title>explite</title>' + r(2, 4, 12, 8.5, 1.5, back) + r(2, 6.5, 30, 27, 2.5, back) + r(5.5, 8, 26.5, 16, 1, paper) + r(2, 11.5, 30, 27, 2.5, ACCENT)
            + f'<path d="M25.500 25.500L29.800 29.800" stroke="{ring}" stroke-width="4" stroke-linecap="round"/><circle cx="20.500" cy="20.500" r="7.200" fill="{ring}"/><circle cx="20.500" cy="20.500" r="5.300" fill="{paper}"/>'
            + r(17, 18.3, 24, 19.6, .6, line) + r(17, 21.4, 22, 22.7, .6, line) + "</svg>\n")


if __name__ == "__main__":
    for KOREAN, lang in ((False, ""), (True, "-ko")):
        for name, f, t in (("tour", tour, 1.6), ("tree", tree_card, 5), ("search", search_card, 2.5), ("anywhere", anywhere_card, 5), ("themes", theme_card, 0.3), ("groups", groups_card, 9.0)):
            (HERE / f"{name}{lang}.svg").write_text(f(), "utf-8")
            (HERE / f"{name}{lang}-still.svg").write_text(f(t), "utf-8")
    (HERE / "logo.svg").write_text(logo(), "utf-8")
