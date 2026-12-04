@echo off
setlocal

set "CLIENT_ROOT=%~dp0"
set "JAVA_EXE=%CLIENT_ROOT%runtime\java\bin\java.exe"
set "ODL_JAR=%CLIENT_ROOT%lib\opendataloader-pdf-cli.jar"
set "FLYER_EXE=%CLIENT_ROOT%app\flyer-check\flyer-check.exe"

if not exist "%JAVA_EXE%" (
  echo [FAIL] Bundled Java was not found.
  exit /b 2
)
if not exist "%ODL_JAR%" (
  echo [FAIL] OpenDataLoader JAR was not found.
  exit /b 2
)
if not exist "%FLYER_EXE%" (
  echo [FAIL] Flyer Check executable was not found.
  exit /b 2
)

echo [OK] Bundled Java:
"%JAVA_EXE%" -version
echo.
echo [OK] OpenDataLoader CLI:
"%JAVA_EXE%" -Djava.awt.headless=true -jar "%ODL_JAR%" --export-options >nul 2>&1
if errorlevel 1 (
  echo [FAIL] OpenDataLoader could not start.
  exit /b 1
)
echo OpenDataLoader is ready.
echo.
echo [OK] Flyer Check CLI:
set "OPENDATALOADER_CLIENT_HOME=%CLIENT_ROOT%"
"%FLYER_EXE%" --help >nul 2>&1
if errorlevel 1 (
  echo [FAIL] Flyer Check could not start.
  exit /b 1
)
echo Flyer Check is ready.
exit /b 0
