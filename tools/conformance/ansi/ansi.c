/* ansi.c - the bridge's ANSI-rejection conformance plugin.
 *
 * Original code for the plugin-bridge acceptance test. This DLL
 * answers isUnicode with FALSE, exercising the bridge's ANSI gate:
 * the reference refuses such a plugin before setInfo, and so does
 * the bridge. The plugin records any protocol call it receives in
 * the marker file, so the test can prove the rejection happened
 * before setInfo ran.
 *
 * The interface shapes are the same interface facts the hello plugin
 * declares; see hello.c for the provenance note.
 */

#include <windows.h>

typedef struct BridgeNppData {
    HWND nppHandle;
    HWND sciMain;
    HWND sciSecond;
} BridgeNppData;

typedef struct BridgeShortcutKey {
    unsigned char isCtrl;
    unsigned char isAlt;
    unsigned char isShift;
    unsigned char key;
} BridgeShortcutKey;

typedef struct BridgeFuncItem {
    wchar_t itemName[64];
    void (*func)(void);
    int cmdId;
    unsigned char init2Check;
    BridgeShortcutKey *shortcut;
} BridgeFuncItem;

typedef struct BridgeNotification {
    HWND from;
    uintptr_t idFrom;
    unsigned int code;
} BridgeNotification;

static BridgeFuncItem g_items[1];

/* Appends one ASCII line to the marker file, when configured. */
static void append_marker(const char *text, DWORD length)
{
    wchar_t path[MAX_PATH];
    DWORD name_length = GetEnvironmentVariableW(
        L"BRIDGE_HELLO_MARKER", path, (DWORD)(sizeof(path) / sizeof(path[0])));
    if (name_length == 0 || name_length >= MAX_PATH) {
        return;
    }
    HANDLE file = CreateFileW(path, FILE_APPEND_DATA,
                              FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                              OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        return;
    }
    DWORD written = 0;
    WriteFile(file, text, length, &written, NULL);
    CloseHandle(file);
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved)
{
    (void)instance;
    (void)reason;
    (void)reserved;
    return TRUE;
}

__declspec(dllexport) BOOL isUnicode(void)
{
    append_marker("ansi isUnicode\n", 15);
    return FALSE;
}

__declspec(dllexport) void setInfo(BridgeNppData data)
{
    (void)data;
    /* Reaching this point means the ANSI gate did not hold. */
    append_marker("ansi setInfo\n", 13);
}

__declspec(dllexport) const wchar_t *getName(void)
{
    return L"Ansi Bridge";
}

__declspec(dllexport) BridgeFuncItem *getFuncsArray(int *count)
{
    lstrcpyW(g_items[0].itemName, L"Never shown");
    g_items[0].func = NULL;
    g_items[0].cmdId = 0;
    g_items[0].init2Check = 0;
    g_items[0].shortcut = NULL;
    *count = 1;
    return g_items;
}

__declspec(dllexport) void beNotified(BridgeNotification *notification)
{
    (void)notification;
    append_marker("ansi beNotified\n", 16);
}

__declspec(dllexport) LRESULT messageProc(
    UINT message, WPARAM w_param, LPARAM l_param)
{
    (void)message;
    (void)w_param;
    (void)l_param;
    append_marker("ansi messageProc\n", 17);
    return 0;
}
