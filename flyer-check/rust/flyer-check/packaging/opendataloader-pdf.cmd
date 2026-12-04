@echo off
setlocal

set "CLIENT_ROOT=%~dp0"
set "JAVA_EXE=%CLIENT_ROOT%runtime\java\bin\java.exe"
set "ODL_JAR=%CLIENT_ROOT%lib\opendataloader-pdf-cli.jar"

if not exist "%JAVA_EXE%" (
  echo [ERROR] Bundled Java was not found: "%JAVA_EXE%" 1>&2
  exit /b 2
)

if not exist "%ODL_JAR%" (
  echo [ERROR] OpenDataLoader JAR was not found: "%ODL_JAR%" 1>&2
  exit /b 2
)

"%JAVA_EXE%" -Djava.awt.headless=true -Dapple.awt.UIElement=true -jar "%ODL_JAR%" %*
exit /b %ERRORLEVEL%
