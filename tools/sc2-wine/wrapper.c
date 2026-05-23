// Wrapper that exec's "Battle.net.real.exe" (sibling) with --disable-gpu added
// on the parent invocation. CEF child processes (--type=...) pass through
// unchanged so we don't double-stack flags. Inherits handles so Chromium's
// IPC pipes survive.

// Build (32-bit, matches the real Battle.net.exe PE32 i386):
//   i686-w64-mingw32-gcc -municode -mwindows -O2 -o wrapper.exe wrapper.c

#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#include <windows.h>
#include <wchar.h>

// CEF flag soup for Wine compatibility:
// - --disable-gpu                            : no gpu-process (ANGLE init fails on Wine)
// - --disable-gpu-process-crash-limit        : safety net if gpu still spawned
// - --disable-features=CalculateNativeWinOcclusion,RendererCodeIntegrity :
//      stops Chromium pausing window repaints (white-window-until-alt-tab) and
//      avoids the renderer integrity check that hits Wine API gaps.
// - --disable-background-networking          : Wine's UDP/QUIC stack is slow
// - --disable-quic                           : ditto
// - --disable-renderer-backgrounding         : keep renderer fully active
#define EXTRA L"--disable-gpu --disable-gpu-process-crash-limit " \
              L"--disable-features=CalculateNativeWinOcclusion,RendererCodeIntegrity " \
              L"--disable-background-networking --disable-quic " \
              L"--disable-renderer-backgrounding "

static wchar_t target[MAX_PATH];
static wchar_t fullCmd[32768];

int WINAPI wWinMain(HINSTANCE h, HINSTANCE p, PWSTR cmd, int n) {
    (void)h; (void)p; (void)n;

    wchar_t self[MAX_PATH];
    DWORD nLen = GetModuleFileNameW(NULL, self, MAX_PATH);
    if (nLen == 0) return 1;

    wcsncpy(target, self, MAX_PATH - 1);
    wchar_t *slash = wcsrchr(target, L'\\');
    if (slash) *(slash + 1) = 0;
    wcsncat(target, L"Battle.net.real.exe", MAX_PATH - wcslen(target) - 1);

    PCWSTR args = cmd ? cmd : L"";
    int isChild = (wcsstr(args, L"--type=") != NULL);

    if (isChild) {
        _snwprintf(fullCmd, 32767, L"\"%s\" %s", target, args);
    } else {
        _snwprintf(fullCmd, 32767, L"\"%s\" " EXTRA L"%s", target, args);
    }
    fullCmd[32767] = 0;

    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si));
    si.cb = sizeof(si);
    ZeroMemory(&pi, sizeof(pi));

    if (!CreateProcessW(target, fullCmd, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi)) {
        return (int)GetLastError();
    }
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    return (int)code;
}
