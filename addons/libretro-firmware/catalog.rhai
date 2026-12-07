// libretro's System.dat (https://github.com/libretro/libretro-database, CC BY-SA 4.0): the BIOS
// and firmware files libretro cores use, grouped under a `comment "<Maker> - <Console>"` line,
// one `rom ( name … size … crc … md5 … sha1 … )` line per file. Each becomes a known dump of
// that console, so Romora can tell a good BIOS by its checksum, whatever the emulator.

// The value after `key` in a rom line's words, or "".
fn field(words, key) {
    let i = words.index_of(key);
    if i < 0 || i + 1 >= words.len() { "" } else { words[i + 1] }
}

fn catalog(r, ctx) {
    let firmware = #{};
    let console = "";
    for line in r.dat.split("\n") {
        let t = line;
        t.trim();
        if t.starts_with("comment \"") {
            let name = t.sub_string(9);
            if name.ends_with("\"") { name = name.sub_string(0, name.len() - 1); }
            console = console_slug(name);
            continue;
        }
        if console == "" || !t.starts_with("rom (") { continue; }
        let words = t.split(" ");
        let name = field(words, "name");
        let md5 = field(words, "md5");
        let size = field(words, "size");
        // Quoted names hold a core's sub-folder ("dc/dc_boot.bin"): the file name is what counts.
        // A quoted name with spaces splits into several words; those few are left out.
        if name.starts_with("\"") {
            if name.len() < 3 || !name.ends_with("\"") { continue; }
            name = name.sub_string(1, name.len() - 2);
        }
        let slash = name.index_of("/");
        while slash >= 0 { name = name.sub_string(slash + 1); slash = name.index_of("/"); }
        if name == "" || md5.len() != 32 { continue; }
        if !firmware.contains(console) { firmware[console] = []; }
        let n = 0;
        try { n = parse_int(size); } catch { n = 0; }
        firmware[console].push(#{ name: name, size: n, md5: md5.to_lower() });
    }
    #{ entries: [], firmware: firmware }
}
