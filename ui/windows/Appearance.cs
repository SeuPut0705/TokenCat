using System.Collections.Generic;
using Microsoft.Win32;

namespace TokenPet;

internal static class Text
{
    static readonly Dictionary<string, (string Ko, string En)> Labels = new()
    {
        ["Open"] = ("토큰펫 열기", "Open TokenPet"),
        ["ShowWidget"] = ("미니 위젯 표시", "Show mini widget"),
        ["Exit"] = ("종료", "Quit"),
        ["Settings"] = ("설정", "Settings"),
        ["Back"] = ("돌아가기", "Back"),
        ["Active"] = ("활성 AI", "Active AI"),
        ["Today"] = ("오늘의 토큰", "Today's tokens"),
        ["Speed"] = ("생성 속도", "Output speed"),
        ["WorkingCount"] = ("{0}개 작업 중", "{0} working"),
        ["Cost"] = ("예상 {0}", "Est. {0}"),
        ["Unit"] = ("토큰/초", "tokens/sec"),
        ["NoRate"] = ("미측정", "Unmeasured"),
        ["Sessions"] = ("실시간 세션", "Live sessions"),
        ["Empty"] = ("아직 열린 AI 세션이 없어요", "No open AI sessions yet"),
        ["Unknown"] = ("미확인 AI", "Unknown AI"),
        ["working"] = ("작업 중", "Working"),
        ["thinking"] = ("생각 중", "Thinking"),
        ["waiting"] = ("응답 대기", "Waiting"),
        ["idle"] = ("휴식 중", "Idle"),
        ["error"] = ("오류", "Error"),
        ["Theme"] = ("테마", "Theme"),
        ["System"] = ("시스템", "System"),
        ["Dark"] = ("다크", "Dark"),
        ["Light"] = ("라이트", "Light"),
        ["Language"] = ("언어", "Language"),
        ["Character"] = ("캐릭터", "Character"),
        ["Snow"] = ("스노우", "Snow"),
        ["Cheese"] = ("치즈", "Cheese"),
        ["Tuxedo"] = ("턱시도", "Tuxedo"),
        ["Calico"] = ("삼색이", "Calico"),
        ["Shiba"] = ("시바", "Shiba"),
        ["Fox"] = ("여우", "Fox"),
        ["Updates"] = ("업데이트", "Updates"),
        ["Auto"] = ("자동 확인", "Auto check"),
        ["Check"] = ("지금 확인", "Check now"),
        ["Checking"] = ("확인 중…", "Checking…"),
        ["Available"] = ("새 버전 {0}", "Version {0} available"),
        ["Apply"] = ("업데이트", "Update"),
        ["Applying"] = ("설치 중…", "Installing…"),
        ["Current"] = ("최신 버전입니다", "You're up to date"),
        ["Failed"] = ("업데이트 실패", "Update failed"),
        ["SaveFailed"] = ("설정을 저장하지 못했습니다.", "Couldn't save settings.")
    };

    public static bool English { get; private set; }
    public static string Get(string key) => English ? Labels[key].En : Labels[key].Ko;

    public static void Set(bool english, ResourceDictionary resources)
    {
        English = english;
        foreach (var key in Labels.Keys)
        {
            var text = Get(key);
            if (string.IsNullOrWhiteSpace(text)) throw new InvalidDataException(key);
            resources[key] = text;
        }
    }
}

internal static class Palette
{
    static readonly Dictionary<string, (string Dark, string Light)> Colors = new()
    {
        ["Surface"] = ("#171A21", "#FAFBFE"), ["Edge"] = ("#414650", "#CDD4DD"),
        ["Tile"] = ("#22262F", "#EFF2F7"), ["Hover"] = ("#303641", "#DFE6EE"),
        ["Line"] = ("#343943", "#DCE2EB"), ["Primary"] = ("#F3F5FB", "#161B29"),
        ["Secondary"] = ("#A5AFC2", "#556379"), ["Mint"] = ("#63E6BC", "#007457"),
        ["Selected"] = ("#193D37", "#D5F5E9"), ["Accent"] = ("#73EAC4", "#18765F"),
        ["AccentInk"] = ("#0C2F27", "#FFFFFF"), ["Amber"] = ("#FFC675", "#995800"),
        ["Coral"] = ("#FF9288", "#AE3630"), ["Sky"] = ("#92BDFF", "#315EAD"),
        ["Track"] = ("#4A5261", "#98A2B5"), ["Thumb"] = ("#FFFFFF", "#FFFFFF")
    };

    public static bool IsDark { get; private set; }
    public static void Set(Theme theme, ResourceDictionary resources)
    {
        IsDark = theme == Theme.Dark || (theme == Theme.System &&
            Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme", 1) is 0);
        foreach (var (key, color) in Colors)
        {
            var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(IsDark ? color.Dark : color.Light));
            brush.Freeze();
            resources[key] = brush;
        }
    }

    public static Brush Brush(string key) => (Brush)Application.Current.FindResource(key);
}
