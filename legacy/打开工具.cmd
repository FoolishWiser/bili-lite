@echo off
chcp 65001 >nul
title Bili Lite - Low Bandwidth Player
if exist "%~dp0bili-lite.exe" (
  "%~dp0bili-lite.exe" %*
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0bili-lite.ps1" %*
  pause
)
