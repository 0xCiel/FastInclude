A solution to Visual Studio always freezing up whenever you include large or multiple files at once


Showcase:
Visual Studio built-in Include in project: <br>
https://imgur.com/2Sd43m6 <br>

With FastInclude: <br>
https://imgur.com/Ac67HuH <br>


## Prerequisite: <br>
* Rust -> https://rustup.rs

## Build: <br>
1. `cargo build --release`
or if you're too lazy
https://github.com/0xCiel/FastInclude/releases/download/build/FastIncludeForVisualStudio.exe


## Usage: <br>
`FastIncludeForVisualStudio.exe [-e] <project.vcxproj> <file|folder|file, file..|folder, folder..>` <br>
add `-e` at the first argument if you want to exclude 
