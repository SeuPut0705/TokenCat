using System.Windows.Media.Imaging;

namespace TokenPet.UIKit;

internal static class PetSpriteKit
{
    record Localized(string Ko, string En)
    {
        public string Value => TokenPetI18n.English ? En : Ko;
    }

    record Skin(string Id, Localized Name, Localized Description,
        Dictionary<char,string> Palette, Dictionary<string,string[][]> Frames);
    record Catalog(int Width, int Height, Skin[] Pets);

    static readonly Catalog Data = Kit.Load<Catalog>("pets");
    static readonly Dictionary<Pet, Skin> Skins = Data.Pets.ToDictionary(s => Enum.Parse<Pet>(s.Id, true));
    static readonly Dictionary<(Pet, Mood, int), BitmapSource> Cache = new();
    static readonly Dictionary<Pet, Dictionary<char,uint>> Palettes = Skins.ToDictionary(
        p => p.Key, p => p.Value.Palette.ToDictionary(c => c.Key, c => 0xff000000 | Convert.ToUInt32(c.Value[1..], 16)));
    static readonly Dictionary<Mood,string> Keys = Enum.GetValues<Mood>().ToDictionary(m => m, m => m.ToString().ToLowerInvariant());

    public static int Width => Data.Width;
    public static int Height => Data.Height;
    public static int Frames => Skins[Pet.Snow].Frames["idle"].Length;
    public static string Name(Pet pet) => Skins[pet].Name.Value;
    public static string Description(Pet pet) => Skins[pet].Description.Value;

    // Keep frozen bitmaps only for poses that have actually been drawn.
    public static BitmapSource Get(Pet pet, Mood mood, int frame)
    {
        frame %= Frames;
        if (Cache.TryGetValue((pet, mood, frame), out var bitmap)) return bitmap;
        var set = Skins[pet].Frames[Keys[mood]];
        if (set.Length != Frames || set[frame].Length != Height || set[frame].Any(r => r.Length != Width))
            throw new InvalidDataException($"{pet} {mood} {frame}");
        var pixels = new uint[Height * Width];
        var palette = Palettes[pet];
        int index = 0;
        foreach (var row in set[frame])
            foreach (var ch in row)
                pixels[index++] = ch == '.' ? 0 : palette[ch];
        bitmap = BitmapSource.Create(Width, Height, 96, 96, PixelFormats.Bgra32, null, pixels, Width * 4);
        bitmap.Freeze();
        Cache.Add((pet, mood, frame), bitmap);
        return bitmap;
    }
}
