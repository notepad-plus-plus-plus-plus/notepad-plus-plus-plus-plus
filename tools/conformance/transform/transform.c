/* transform.c - the plugin bridge's M2 conformance plugin: the
 * text-transformer acceptance.
 *
 * Original code for the Notepad++++ plugin-bridge acceptance test.
 * It is written against the documented plugin interface and the
 * documented editor message set (the SCI_* numbers, the struct
 * field orders, and the notification codes are interface facts);
 * it is not derived from any third-party plugin or template. The
 * names here are our own.
 *
 * Behaviour under the bridge (the M2 acceptance line):
 *
 *   - isUnicode returns TRUE.
 *   - setInfo records the editor handle the messages go to.
 *   - getFuncsArray returns two commands: "Upper-case the
 *     selection" and "Report observations". The first reads the
 *     live document's selection through real SendMessage traffic
 *     (GETSELECTIONSTART/END, GETSELTEXT), upper-cases the bytes,
 *     and writes them back through the target range
 *     (SETTARGETSTART/END + REPLACETARGET). The second writes the
 *     plugin's own beNotified counters to the marker file so the
 *     test can prove the plugin observed the document traffic.
 *   - beNotified counts SCN_MODIFIED and SCN_CHARADDED (keeping
 *     the last added character) without touching the document, so
 *     the counting cannot perturb what it counts.
 *
 * The marker file path comes from the BRIDGE_TRANSFORM_MARKER
 * environment variable; every write appends one ASCII line. When
 * the variable is unset the plugin does nothing observable.
 */

#include <windows.h>

/* The real SendMessage traffic needs user32; MSVC does not link it
 * into DLLs by default. */
#pragma comment(lib, "user32")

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

/* The notification header plus the two payload fields this plugin
 * reads. The field order is the interface fact; the host owns the
 * full structure's size. */
typedef struct BridgeNotification {
    HWND from;
    uintptr_t idFrom;
    unsigned int code;
    long long position;  /* byte position */
    int ch;              /* SCN_CHARADDED's character code */
} BridgeNotification;

/* The documented editor message numbers this plugin uses. */
#define SCI_GETMODIFY          2159
#define SCI_GETSELECTIONSTART  2143
#define SCI_GETSELECTIONEND    2145
#define SCI_GETSELTEXT         2161
#define SCI_SETTARGETSTART     2190
#define SCI_SETTARGETEND       2192
#define SCI_REPLACETARGET      2194
#define SCI_GETLENGTH          2006
#define SCI_GETTEXT            2182

/* The notification codes this plugin counts. */
#define SCN_CHARADDED          2001
#define SCN_MODIFIED           2008

/* The recorded handshake. */
static BridgeNppData g_handshake;

/* The plugin's command array; cmdId is filled in by the host. */
static BridgeFuncItem g_items[2];

/* The observation counters beNotified maintains. */
static unsigned g_modified_count;
static unsigned g_charadded_count;
static int g_last_char = -1;

/* Appends one ASCII line to the marker file, when configured. */
static void append_marker(const char *text, DWORD length)
{
    wchar_t path[MAX_PATH];
    DWORD name_length = GetEnvironmentVariableW(
        L"BRIDGE_TRANSFORM_MARKER", path, (DWORD)(sizeof(path) / sizeof(path[0])));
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

/* The selection's extent, straight from the live document. */
static void transform_upper_command(void)
{
    HWND sci = g_handshake.sciMain;
    LRESULT start = SendMessageW(sci, SCI_GETSELECTIONSTART, 0, 0);
    LRESULT end = SendMessageW(sci, SCI_GETSELECTIONEND, 0, 0);
    if (sci == NULL || end <= start) {
        return;
    }
    static char buffer[4096];
    LRESULT length = SendMessageW(sci, SCI_GETSELTEXT, 0, (LPARAM)buffer);
    if (length <= 0 || (size_t)length >= sizeof(buffer) / sizeof(buffer[0])) {
        return;
    }
    for (LRESULT i = 0; i < length; i++) {
        if (buffer[i] >= 'a' && buffer[i] <= 'z') {
            buffer[i] = (char)(buffer[i] - 'a' + 'A');
        }
    }
    SendMessageW(sci, SCI_SETTARGETSTART, (WPARAM)start, 0);
    SendMessageW(sci, SCI_SETTARGETEND, (WPARAM)end, 0);
    SendMessageW(sci, SCI_REPLACETARGET, (WPARAM)-1, (LPARAM)buffer);
}

/* Writes "counts <modified> <charadded> <lastchar> <modify>" and
 * "text <length>" — the plugin's own view of what it observed. */
static void transform_report_command(void)
{
    char line[96];
    lstrcpyA(line, "counts ");
    int used = 7;
    used += format_decimal(line + used, g_modified_count);
    line[used++] = ' ';
    used += format_decimal(line + used, g_charadded_count);
    line[used++] = ' ';
    used += format_decimal(line + used, (uintptr_t)(g_last_char < 0 ? 0 : (unsigned char)g_last_char));
    line[used++] = ' ';
    used += format_decimal(line + used, (uintptr_t)SendMessageW(g_handshake.sciMain, SCI_GETMODIFY, 0, 0));
    line[used++] = '\n';
    append_marker(line, (DWORD)used);

    lstrcpyA(line, "text ");
    used = 5;
    used += format_decimal(line + used, (uintptr_t)SendMessageW(g_handshake.sciMain, SCI_GETLENGTH, 0, 0));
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
    return L"Transform Bridge";
}

__declspec(dllexport) BridgeFuncItem *getFuncsArray(int *count)
{
    lstrcpyW(g_items[0].itemName, L"Upper-case the selection");
    g_items[0].func = transform_upper_command;
    g_items[0].cmdId = 0;
    g_items[0].init2Check = 0;
    g_items[0].shortcut = NULL;

    lstrcpyW(g_items[1].itemName, L"Report observations");
    g_items[1].func = transform_report_command;
    g_items[1].cmdId = 0;
    g_items[1].init2Check = 0;
    g_items[1].shortcut = NULL;

    *count = 2;
    return g_items;
}

__declspec(dllexport) void beNotified(BridgeNotification *notification)
{
    if (notification == NULL) {
        return;
    }
    if (notification->code == SCN_MODIFIED) {
        g_modified_count++;
    } else if (notification->code == SCN_CHARADDED) {
        g_charadded_count++;
        g_last_char = notification->ch;
    }
}

__declspec(dllexport) LRESULT messageProc(
    UINT message, WPARAM w_param, LPARAM l_param)
{
    (void)message;
    (void)w_param;
    (void)l_param;
    return 0;
}
