using System.Text;

namespace LlamaLauncher;

// The header of a .basalt model file (Basalt's include/basalt/core/model_format.hpp). Version 2 is a pack of one file;
// version 3, read by Basalt 0.8 and newer, may also come in parts (NAME-01.basalt, NAME-02.basalt, ...). Part 1 lists
// every section and the size of each later part, so it is the only file a user or the engine names.
public sealed class BasaltPack
{
    const string FirstSuffix = "-01.basalt";
    const int MaxSections = 511, HeaderBytes = 64 * 1024;
    public sealed record Section(int Part, long Offset, long Size);
    public int Version { get; private init; }
    public long Bytes { get; private init; }
    public IReadOnlyList<string> Files { get; private init; } = Array.Empty<string>();
    public IReadOnlyDictionary<string, Section> Sections { get; private init; } = new Dictionary<string, Section>();

    public static bool IsPackPath(string path) => path.EndsWith(".basalt", StringComparison.OrdinalIgnoreCase);

    static (uint Version, uint Count, ulong Bytes, int Part, int Extra, byte[] Id) Header(BinaryReader r)
    {
        if (Encoding.ASCII.GetString(r.ReadBytes(8)) != "BASALTMF")
            throw new InvalidDataException("The selected file is not a Basalt model pack.");
        uint version = r.ReadUInt32();
        if (version is not 2 and not 3)
            throw new InvalidDataException(version < 2
                ? "This Basalt pack uses the old version 1 format. Convert it with Basalt's tools/migrations/basalt_v1_to_v2.py."
                : $"This Basalt pack uses format version {version}, which this launcher does not know. Update the launcher.");
        uint count = r.ReadUInt32();
        ulong bytes = r.ReadUInt64();
        int part = r.ReadByte(), extra = r.ReadByte();
        r.ReadBytes(6);
        byte[] id = r.ReadBytes(32);
        if (count > MaxSections || 64 + (long)count * 128 + (long)extra * 40 > HeaderBytes || id.Length != 32
            || bytes != (ulong)r.BaseStream.Length || (version == 2 && (part != 0 || extra != 0)))
            throw new InvalidDataException("The Basalt pack is incomplete or has an invalid header.");
        return (version, count, bytes, part, extra, id);
    }

    public static BasaltPack Read(string path)
    {
        try
        {
            using var stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
            using var r = new BinaryReader(stream, Encoding.ASCII);
            var head = Header(r);
            if (head.Part != 0)
                throw new InvalidDataException($"This is part {head.Part + 1} of a Basalt pack. Choose the file that ends in {FirstSuffix} instead.");
            var entries = new List<(string Name, int Part, ulong Offset, ulong Size)>();
            for (uint i = 0; i < head.Count; i++)
            {
                string name = Encoding.ASCII.GetString(r.ReadBytes(64)).TrimEnd('\0');
                ulong offset = r.ReadUInt64(), size = r.ReadUInt64();
                r.ReadBytes(32);
                int part = r.ReadByte();
                r.ReadBytes(15);
                entries.Add((name, head.Version == 2 ? 0 : part, offset, size));
            }
            var files = new List<string> { path };
            var sizes = new List<ulong> { head.Bytes };
            if (head.Extra > 0 && !path.EndsWith(FirstSuffix, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException($"The first file of a Basalt pack in parts must keep its name ending in {FirstSuffix}, so Basalt can find the others.");
            for (int i = 1; i <= head.Extra; i++)
            {
                ulong size = r.ReadUInt64();
                byte[] id = r.ReadBytes(32);
                string file = path[..^FirstSuffix.Length] + $"-{i + 1:00}.basalt", shown = Path.GetFileName(file);
                if (!File.Exists(file))
                    throw new InvalidDataException($"A part of the Basalt pack is missing: {shown}. Keep all parts in the same folder.");
                using var later = File.Open(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
                if ((ulong)later.Length != size)
                    throw new InvalidDataException($"A part of the Basalt pack is incomplete: {shown}. Download it again.");
                using var lr = new BinaryReader(later, Encoding.ASCII);
                var own = Header(lr);
                if (own.Part != i || !own.Id.AsSpan().SequenceEqual(id))
                    throw new InvalidDataException($"{shown} belongs to a different Basalt pack.");
                files.Add(file);
                sizes.Add(size);
            }
            var sections = new Dictionary<string, Section>(StringComparer.Ordinal);
            foreach (var e in entries)
            {
                if (e.Part >= sizes.Count || e.Offset > sizes[e.Part] || e.Size > sizes[e.Part] - e.Offset)
                    throw new InvalidDataException("The Basalt pack has an invalid section.");
                sections[e.Name] = new(e.Part, (long)e.Offset, (long)e.Size);
            }
            return new BasaltPack { Version = (int)head.Version, Bytes = (long)sizes.Aggregate(0UL, (a, b) => a + b), Files = files, Sections = sections };
        }
        catch (EndOfStreamException) { throw new InvalidDataException("The Basalt pack is incomplete or has an invalid header."); }
    }

    public byte[] ReadSection(string name, long limit)
    {
        if (!Sections.TryGetValue(name, out var s) || s.Size > limit)
            throw new InvalidDataException($"The Basalt pack has no readable {name} section.");
        using var stream = File.Open(Files[s.Part], FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
        stream.Position = s.Offset;
        var bytes = new byte[s.Size];
        stream.ReadExactly(bytes);
        return bytes;
    }

    // Some encoders (Mistral 5, Muse Glimmer) are stored with the text tensors instead of a projector section; the metadata names them.
    public bool HasVision(ModelInfo? model) => Sections.ContainsKey("vision/mmproj")
        || (model != null && model.Metadata.GetValueOrDefault(model.Architecture + ".vision.block_count") is long n && n > 0);

    // The pack carries a drafter for speculative decoding: an MTP head, or a block drafter in a section of its own.
    public bool HasDrafter => Sections.Keys.Any(k => k.StartsWith("mtp/", StringComparison.Ordinal)
        || k.StartsWith("dspark/", StringComparison.Ordinal) || k is "dflash2" or "dmtp" or "dfly" or "assistant");
}
