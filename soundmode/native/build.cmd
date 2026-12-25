@echo off
rem Build the native helpers with the C# compiler that ships with Windows (.NET Framework 4.x). No downloads.
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
rem publisher and version for the file properties: security tools show them when they ask about a program
set /p VER=<"..\..\VERSION"
set "INFO=%TEMP%\dac-version-%RANDOM%.cs"
>"%INFO%" echo [assembly: System.Reflection.AssemblyCompany("QuanNH26")] [assembly: System.Reflection.AssemblyProduct("Dolby Access Custom")] [assembly: System.Reflection.AssemblyVersion("%VER%")]
"%CSC%" /nologo /optimize /platform:x64 /out:audiohelper.exe audiohelper.cs "%INFO%" || goto :fail
"%CSC%" /nologo /optimize /platform:x64 /out:play71.exe play71.cs "%INFO%" || goto :fail
"%CSC%" /nologo /optimize /platform:x64 /target:winexe /out:bridge.exe bridge.cs "%INFO%" || goto :fail
del "%INFO%"
exit /b 0
:fail
del "%INFO%"
exit /b 1
