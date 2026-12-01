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


## Visual Studio Extension <br>
this one is just a quick wrapper cuz I couldn't bother writing it again in c# 

Showcase: <br>
https://github.com/user-attachments/assets/33180c13-73ba-450c-9f29-608057bf7357

check release to download it
