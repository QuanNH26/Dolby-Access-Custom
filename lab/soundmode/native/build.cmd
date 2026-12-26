@echo off
rem Build the measuring helpers with the C# compiler that ships with Windows (.NET Framework 4.x). No downloads.
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
"%CSC%" /nologo /optimize /platform:x64 /out:audiohelper.exe audiohelper.cs || exit /b 1
"%CSC%" /nologo /optimize /platform:x64 /out:play71.exe play71.cs || exit /b 1
