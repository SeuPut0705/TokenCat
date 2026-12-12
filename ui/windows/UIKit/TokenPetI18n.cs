namespace TokenPet.UIKit;

internal static class TokenPetI18n
{
    record Catalog(Dictionary<string,string> Ko, Dictionary<string,string> En);
    static readonly Catalog Data = Kit.Load<Catalog>("i18n");
    public static bool English { get; private set; }
    public static string Get(string key) => (English ? Data.En : Data.Ko)[key];
    public static string Format(string key, object value) => string.Format(Get(key), value);
    public static string Provider(string id) =>
        (English ? Data.En : Data.Ko).GetValueOrDefault("provider_" + id, Get("unknown"));

    public static void Set(bool english, ResourceDictionary resources)
    {
        English = english;
        if (!Data.Ko.Keys.ToHashSet().SetEquals(Data.En.Keys)) throw new InvalidDataException("i18n.json");
        foreach (var (key, text) in English ? Data.En : Data.Ko)
        {
            if (string.IsNullOrWhiteSpace(text)) throw new InvalidDataException(key);
            resources["L." + key] = text;
        }
        foreach (var pet in Enum.GetValues<Pet>())
        {
            resources["Pet." + pet] = PetSpriteKit.Name(pet);
            resources["Description." + pet] = PetSpriteKit.Description(pet);
        }
    }
}
