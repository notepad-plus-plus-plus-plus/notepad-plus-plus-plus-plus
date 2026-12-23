/* hello.c - the plugin bridge's M1 conformance plugin.
 *
 * Original code for the Notepad++++ plugin-bridge acceptance test.
 * It is written against the documented plugin interface (the export
 * set, the two structures below, and the call sequence the bridge
 * implements); it is not derived from any third-party plugin or
 * template. The structure field orders are interface facts; the
 * names here are our own.
 *
 * Behaviour under the bridge:
 *
 *   - isUnicode returns TRUE (this is the Unicode build).
 *   - setInfo records the three window handles; the first command
 *     writes them to the marker file so the test can see that the
 *     by-value struct call delivered the right values.
 *   - getFuncsArray returns three entries: a command, a separator,
 *     and a second command. The host assigns and writes back the
 *     command ids; the second command writes the id it received,
 *     proving the write-back reached the plugin's own memory.
 *   - beNotified writes the notification code to the marker file;
 *     the test uses the READY and SHUTDOWN waves.
 *   - messageProc returns 0 and records nothing.
 *
 * The marker file path comes from the BRIDGE_HELLO_MARKER
 * environment variable; every write appends one ASCII line. When the
 * variable is unset the plugin does nothing observable.
 */

#include <windows.h>

/* The interface shapes, in our own words. */
typedef struct BridgeNppData {
    HWND nppHandle;      /* the application main window */
    HWND sciMain;        /* view 0's editor window */
    HWND sciSecond;      /* view 1's editor window */
} BridgeNppData;

typedef struct BridgeShortcutKey {
    unsigned char isCtrl; /* BOOL on the wire, one byte */
    unsigned char isAlt;
    unsigned char isShift;
    unsigned char key;    /* virtual-key code */
} BridgeShortcutKey;

typedef struct BridgeFuncItem {
    wchar_t itemName[64]; /* NUL-terminated menu caption */
    void (*func)(void); /* null renders as a separator */
    int cmdId;            /* the host writes the assigned id here */
    unsigned char init2Check; /* non-zero starts checked */
    BridgeShortcutKey *shortcut; /* optional, null here */
} BridgeFuncItem;

typedef struct BridgeNotification {
    /* Only the leading header matters to this plugin. */
    HWND from;
    uintptr_t idFrom;
    unsigned int code;
    /* The full structure is larger; the host owns its size. */
} BridgeNotification;

/* The recorded handshake. */
static BridgeNppData g_handshake;

/* The plugin's command array; cmdId is filled in by the host. */
static BridgeFuncItem g_items[3];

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

/* Formats a pointer value as sixteen hex digits into buffer[0..16]. */
static void format_hex(char *buffer, uintptr_t value)
{
    for (int i = 15; i >= 0; i--) {
        unsigned digit = (unsigned)(value & 0xF);
        buffer[i] = (char)(digit < 10 ? '0' + digit : 'a' + digit - 10);
        value >>= 4;
    }
}

/* Copies decimal digits of a non-negative value into buffer,
 * returning the digit count. */
static int format_decimal(char *buffer, uintptr_t value)
{
    char reversed[24];
    int count = 0;
    do {
        reversed[count++] = (char)('0' + (value % 10));
        value /= 10;
    } while (value != 0);
    for (int i = 0; i < count; i++) {
        buffer[i] = reversed[count - 1 - i];
    }
    return count;
}

/* Writes "handles <n> <main> <second>" with the handshake values. */
static void hello_about_command(void)
{
    char line[64];
    lstrcpyA(line, "handles ");
    int used = 8;
    format_hex(line + used, (uintptr_t)g_handshake.nppHandle);
    used += 16;
    line[used++] = ' ';
    format_hex(line + used, (uintptr_t)g_handshake.sciMain);
    used += 16;
    line[used++] = ' ';
    format_hex(line + used, (uintptr_t)g_handshake.sciSecond);
    used += 16;
    line[used++] = '\n';
    append_marker(line, (DWORD)used);
}

/* Writes "cmd <id>" with the id the host wrote into the array. */
static void hello_id_command(void)
{
    char line[24];
    lstrcpyA(line, "cmd ");
    int used = 4;
    used += format_decimal(line + used, (uintptr_t)g_items[2].cmdId);
    line[used++] = '\n';
    append_marker(line, (DWORD)used);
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
    return TRUE;
}

__declspec(dllexport) void setInfo(BridgeNppData data)
{
    g_handshake = data;
}

__declspec(dllexport) const wchar_t *getName(void)
{
    return L"Hello Bridge";
}

__declspec(dllexport) BridgeFuncItem *getFuncsArray(int *count)
{
    lstrcpyW(g_items[0].itemName, L"About the bridge");
    g_items[0].func = hello_about_command;
    g_items[0].cmdId = 0;
    g_items[0].init2Check = 0;
    g_items[0].shortcut = NULL;

    lstrcpyW(g_items[1].itemName, L"-");
    g_items[1].func = NULL; /* the separator entry */
    g_items[1].cmdId = 0;
    g_items[1].init2Check = 0;
    g_items[1].shortcut = NULL;

    lstrcpyW(g_items[2].itemName, L"Report the command id");
    g_items[2].func = hello_id_command;
    g_items[2].cmdId = 0;
    g_items[2].init2Check = 1;
    g_items[2].shortcut = NULL;

    *count = 3;
    return g_items;
}

__declspec(dllexport) void beNotified(BridgeNotification *notification)
{
    if (notification == NULL) {
        return;
    }
    char line[20];
    lstrcpyA(line, "notify ");
    int used = 7;
    used += format_decimal(line + used, notification->code);
    line[used++] = '\n';
    append_marker(line, (DWORD)used);
}

__declspec(dllexport) LRESULT messageProc(
    UINT message, WPARAM w_param, LPARAM l_param)
{
    (void)message;
    (void)w_param;
    (void)l_param;
    return 0;
}
