using System.Collections.Generic;
using System.Windows.Media.Imaging;

namespace TokenPet;

// Original 32×22 tiles. Each coat shares a skeleton, with separately posed paws,
// spine, tail, ears and face. The outer ink follows the silhouette of the pose.
internal sealed class Sprites
{
    public const int Width = 32, Height = 22, Frames = 8;
    const uint Ink = 0xff181722, Cream = 0xfffff6df, Pink = 0xffff9298, Gold = 0xffffbb50;
    const uint Black = 0xff373947, Ginger = 0xffef8a39;
    static readonly Dictionary<(Pet, Mood, int), BitmapSource> Cache = new();

    readonly uint[] pixels = new uint[Width * Height];
    readonly Pet pet;
    readonly uint coat, shade;
    readonly bool canine;

    Sprites(Pet pet)
    {
        this.pet = pet;
        canine = pet is Pet.Shiba or Pet.Fox;
        (coat, shade) = pet switch
        {
            Pet.Snow => (0xfffffdf9u, 0xffccd3e8u),
            Pet.Cheese => (0xffffbd55u, 0xffde7a28u),
            Pet.Tuxedo => (0xff464857u, 0xff313240u),
            Pet.Calico => (Cream, 0xffeabfa5u),
            Pet.Shiba => (0xffe89b50u, 0xffbe6a34u),
            _ => (0xffff7238u, 0xffb44b34u)
        };
    }

    public static BitmapSource Get(Pet pet, Mood mood, int frame)
    {
        var key = (pet, mood, frame % Frames);
        if (!Cache.TryGetValue(key, out var bitmap))
        {
            bitmap = new Sprites(pet).Draw(mood, key.Item3);
            Cache.Add(key, bitmap);
        }
        return bitmap;
    }

    void Box(int x, int y, int w, int h, uint color)
    {
        for (int r = y; r < y + h; r++)
            for (int c = x; c < x + w; c++)
                pixels[r * Width + c] = color;
    }

    BitmapSource Draw(Mood mood, int f)
    {
        bool run = mood is Mood.Working or Mood.Hyper;
        bool sleep = mood == Mood.Sleeping;
        int wag = ((int[])[0, 1, 2, 2, 1, 0, -1, -1])[f];
        int rise = run ? f % 4 is 0 or 1 ? 1 : 0 : f is 2 or 3 or 4 ? 1 : 0;
        int back = (sleep ? 12 : 8) - rise;
        if (run)
        {
            int reach = mood == Mood.Hyper ? 4 : 3;
            int[] stride = [-reach, -2, 0, 2, reach, 2, 0, -2];
            for (int i = 0; i < 4; i++)
            {
                int phase = (f + (i is 0 or 3 ? 4 : 0)) % Frames;
                int hip = ((int[])[10, 9, 20, 21])[i];
                int foot = hip + stride[phase];
                int y = 19 - (phase >= 4 ? 2 : rise);
                uint fur = i is 0 or 2 ? shade : coat;
                Box((hip + foot) / 2, 13, 3, y - 13, fur);
                Box(foot, y - 1, 3, 2, pet == Pet.Fox ? Black : fur);
                Box(foot + 1, y, 3, 1, pet == Pet.Fox ? Black : Cream);
            }
        }
        if (!sleep)
        {
            int tail = pet == Pet.Fox ? 5 : canine ? 4 : 3;
            Box(6, back + 2, 5, tail, coat);
            Box(4, back, 4, tail + 1, coat);
            Box(3, back - 2 - wag, tail, 4 + wag, coat);
            Box(3, back - 3 - wag, tail, 2, pet == Pet.Calico ? Black : Cream);
            if (pet == Pet.Shiba)
            {
                Box(3, back - 4 - wag, 6, 4, coat);
                Box(6, back - 2 - wag, 3, 3, Cream);
            }
            if (pet == Pet.Fox)
            {
                Box(1, back - 5 - wag, 3, 4, Cream);
                Box(2, back - 3 - wag, 4, 3, Cream);
                Box(2, back - wag, 5, 3, coat);
            }
        }

        Box(9, back, 13, 8, coat);
        Box(7, back + 2, 17, 6, coat);
        Box(9, back + 7, 13, 1, shade);
        if (pet == Pet.Cheese)
            for (int i = 10; i <= 16; i += 3) Box(i, back, 1, i == 13 ? 4 : 2, shade);
        if (pet == Pet.Calico)
        {
            Box(9, back, 4, 4, Ginger);
            Box(8, back + 1, 3, 3, Ginger);
            Box(13, back + 2, 3, 3, Black);
        }
        if (!run && !sleep)
        {
            Box(8, 14, 15, 5, coat);
            Box(14, 15, 9, 4, Cream);
            Box(9, 18, 6, 2, shade);
            for (int i = 16; i <= 21; i += 5)
            {
                Box(i, 17, 3, 3, pet == Pet.Fox ? Black : coat);
                Box(i, 19, 3, 1, pet == Pet.Fox ? Black : Cream);
                Box(i - 1, 17, 1, 3, shade);
            }
        }
        int headY = sleep ? 8 : (run ? 4 : 3) - rise;
        Face(run ? 15 : 13, headY, sleep || (!run && f == 6), mood, f);
        if (sleep)
        {
            Box(5, 14, 4, 5, coat);
            Box(7, 16, 8, 5, shade);
            Box(10, 17, 8, 4, coat);
            Box(15, 18, 5, 3, Cream);
            Box(17, 17, 3, 2, Cream);
            int z = f / 4;
            Box(6, 6 - z, 3, 1, Cream);
            Box(7, 7 - z, 1, 1, Cream);
            Box(6, 8 - z, 3, 1, Cream);
            Box(10, 2 - z, 4, 1, Cream);
            Box(12, 3 - z, 1, 1, Cream);
            Box(11, 4 - z, 1, 1, Cream);
            Box(10, 5 - z, 4, 1, Cream);
        }
        if (mood == Mood.Alert)
        {
            Box(29, 2 + rise, 2, 4, Gold);
            Box(29, 7 + rise, 2, 1, Gold);
        }
        // Expand only the outer edges, preserving small facial details.
        var outlined = (uint[])pixels.Clone();
        for (int i = Width; i < pixels.Length - Width; i++)
        {
            if (pixels[i] == 0) continue;
            if (pixels[i - 1] == 0) outlined[i - 1] = Ink;
            if (pixels[i + 1] == 0) outlined[i + 1] = Ink;
            if (pixels[i - Width] == 0) outlined[i - Width] = Ink;
            if (pixels[i + Width] == 0) outlined[i + Width] = Ink;
        }
        var image = BitmapSource.Create(Width, Height, 96, 96, PixelFormats.Bgra32, null, outlined, Width * 4);
        image.Freeze();
        return image;
    }

    void Face(int x, int y, bool blink, Mood mood, int f)
    {
        void Rect(int dx, int dy, int w, int h, uint color) => Box(x + dx, y + dy, w, h, color);
        for (int i = 0; i <= 1; i++)
        {
            int ear = i == 0 ? 1 : 11;
            uint fur = pet == Pet.Calico ? i == 0 ? Black : Ginger : coat;
            int tip = ear + i * 2;
            int lift = canine || (mood == Mood.Waiting && f is 1 or 2) ? 1 : 0;
            Rect(tip, -lift, 2, 4, pet == Pet.Fox ? Black : fur);
            Rect(ear + i, 1, 3, 3, fur);
            Rect(ear, 2, 4, 3, fur);
            Rect(ear + 1, 2, 2, 2, Pink);
        }
        Rect(3, 3, 10, 9, coat);
        Rect(1, 4, 14, 7, coat);
        Rect(0, 6, 16, 4, coat);
        Rect(2, 10, 12, 1, shade);
        Rect(4, 10, 8, 2, Cream);
        if (pet == Pet.Calico)
        {
            Rect(1, 4, 4, 2, Black);
            Rect(3, 3, 3, 2, Black);
            Rect(10, 3, 3, 3, Ginger);
            Rect(12, 4, 3, 4, Ginger);
        }
        if (pet == Pet.Cheese)
        {
            Rect(5, 3, 1, 2, shade);
            Rect(8, 3, 1, 3, shade);
            Rect(11, 3, 1, 2, shade);
        }
        if (pet == Pet.Tuxedo) Rect(8, 6, 2, 4, Cream);
        if (canine)
        {
            Rect(1, 8, 14, 3, Cream);
            Rect(4, 5, 2, 1, Cream);
            Rect(11, 5, 2, 1, Cream);
        }
        Rect(6, 8, 6, 3, Cream);
        uint eyes = pet == Pet.Tuxedo ? 0xffbaf698 : Ink;
        for (int i = 4; i <= 11; i += 7)
        {
            if (blink) Rect(i - 1, 8, 3, 1, eyes);
            else Rect(i, 6, 2, 3, eyes);
        }
        Rect(2, 9, 2, 1, Pink);
        Rect(13, 9, 2, 1, Pink);
        Rect(8, 8, 2, 1, canine ? Ink : 0xffbf5d61);
        Rect(7, 9, 1, 1, Ink);
        Rect(10, 9, 1, 1, Ink);
        if (pet == Pet.Shiba)
        {
            Rect(7, 8, 4, 1, Ink);
            Rect(8, 9, 2, 1, Ink);
        }
        if (canine || mood == Mood.Hyper) Rect(8, 10, 2, 1, Pink);
    }
}
