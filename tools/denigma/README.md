# The Finale reader

VillaWolf opens Finale's `.mus` and `.musx` files with [denigma](https://github.com/openmusx/denigma), an
independent open-source converter (MIT). It is a separate small program: VillaWolf runs it on a copy of the
file, takes the MusicXML it writes, and imports that.

The published denigma downloads up to 3.1 can't read `.mus` yet, so it is built from source, at the commit
named in `COMMIT`. denigma in turn pins the version of every library it fetches.

    Windows   tools\denigma\build.cmd       needs the Visual Studio C++ build tools (with CMake)
    Linux     sh tools/denigma/build.sh     needs git, cmake 3.22+, ninja and a C++20 compiler

Both put the program and its licence texts into `target/release`, beside VillaWolf. The first build takes a
while. Any installation has to keep `denigma` (`denigma.exe`) beside the VillaWolf program, or in
`/usr/lib/villawolf` on Linux. `VILLAWOLF_DENIGMA` can name another place.

To try the import on a folder of files:

    VILLAWOLF_FINALE_TESTS=/some/folder cargo test --release a_folder_of_real_files -- --nocapture
