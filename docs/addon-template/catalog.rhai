// Turns what the source answered into Romora entries (addons/schema/v1/entry.schema.json).
// `responses.list` is the answer of the request with id "list" in addon.json; `context` holds
// the player's settings for this Addon (`context.fields`) and the app's version.
//
// The source in this example answers:
//   [{ "slug": "my-port", "title": "My Port", "repo": "someone/my-port", "zip": "MyPort-*-Windows.zip", "console": "n64", "game": "Some Game" }]

fn catalog(responses, context) {
    let out = [];
    for item in responses.list {
        // Skip what Romora can't use rather than failing the whole list.
        if item.repo == () || item.title == () { continue; }
        out.push(#{
            id: item.slug,
            name: item.title,
            kind: "port",
            source: #{ repo: item.repo },
            games: [#{ platform: console_slug(item.console), title: item.game }],
            builds: [#{ platform: "windows-x86_64", glob: item.zip }]
        });
    }
    out
}
