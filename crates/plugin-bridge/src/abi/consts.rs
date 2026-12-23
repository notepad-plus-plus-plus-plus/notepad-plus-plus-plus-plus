//! Generated ABI constants for the Notepad++ plugin bridge.
//!
//! DO NOT EDIT BY HAND. Regenerate with `tools/gen_constants.py`
//! (see that script for the provenance note). The values are interface
//! facts read from the behavioural reference headers: Notepad++ 8.9.9.1
//! snapshot `Notepad_plus_msgs.h`, `resource.h`, `Docking.h`,
//! `dockingResource.h`, `NppConstants.h`, and Scintilla 5.7.0
//! `Scintilla.h`. Names and numbers are unprotectable interface
//! requirements; the emitted Rust is original.
// Message-number bases and command-ID ranges
/// NPPMSG base value
pub const NPPMSG: u32 = 0x000007e8;
/// RUNCOMMAND_USER base value
pub const RUNCOMMAND_USER: u32 = 0x00000fb8;
/// NPPN_FIRST base value
pub const NPPN_FIRST: u32 = 0x000003e8;
/// DMM_MSG base value
pub const DMM_MSG: u32 = 0x00005000;
/// DMN_FIRST base value
pub const DMN_FIRST: u32 = 0x0000041a;
/// ID_PLUGINS_CMD range bound
pub const ID_PLUGINS_CMD: u32 = 0x000055f0;
/// ID_PLUGINS_CMD_LIMIT range bound
pub const ID_PLUGINS_CMD_LIMIT: u32 = 0x000059d7;
/// ID_PLUGINS_CMD_DYNAMIC range bound
pub const ID_PLUGINS_CMD_DYNAMIC: u32 = 0x000059d8;
/// ID_PLUGINS_CMD_DYNAMIC_LIMIT range bound
pub const ID_PLUGINS_CMD_DYNAMIC_LIMIT: u32 = 0x000061a7;
/// MARKER_PLUGINS range bound
pub const MARKER_PLUGINS: u32 = 0x00000001;
/// MARKER_PLUGINS_LIMIT range bound
pub const MARKER_PLUGINS_LIMIT: u32 = 0x0000000f;
/// INDICATOR_PLUGINS range bound
pub const INDICATOR_PLUGINS: u32 = 0x00000009;
/// INDICATOR_PLUGINS_LIMIT range bound
pub const INDICATOR_PLUGINS_LIMIT: u32 = 0x00000014;
// NPPM_* application messages (plugin -> host)
/// NPPM message number
pub const NPPM_ACTIVATEDOC: u32 = 0x00000804;
/// NPPM message number
pub const NPPM_ADDSCNMODIFIEDFLAGS: u32 = 0x0000085d;
/// NPPM message number
pub const NPPM_ADDTOOLBARICON_DEPRECATED: u32 = 0x00000811;
/// NPPM message number
pub const NPPM_ADDTOOLBARICON_FORDARKMODE: u32 = 0x0000084d;
/// NPPM message number
pub const NPPM_ALLOCATECMDID: u32 = 0x00000839;
/// NPPM message number
pub const NPPM_ALLOCATEINDICATOR: u32 = 0x00000859;
/// NPPM message number
pub const NPPM_ALLOCATEMARKER: u32 = 0x0000083a;
/// NPPM message number
pub const NPPM_ALLOCATESUPPORTED_DEPRECATED: u32 = 0x00000838;
/// NPPM message number
pub const NPPM_CREATELEXER: u32 = 0x00000856;
/// NPPM message number
pub const NPPM_CREATESCINTILLAHANDLE: u32 = 0x000007fc;
/// NPPM message number
pub const NPPM_DARKMODESUBCLASSANDTHEME: u32 = 0x00000858;
/// NPPM message number
pub const NPPM_DECODESCI: u32 = 0x00000803;
/// NPPM message number
pub const NPPM_DESTROYSCINTILLAHANDLE_DEPRECATED: u32 = 0x000007fd;
/// NPPM message number
pub const NPPM_DISABLEAUTOUPDATE: u32 = 0x00000847;
/// NPPM message number
pub const NPPM_DMMGETPLUGINHWNDBYNAME: u32 = 0x00000813;
/// NPPM message number
pub const NPPM_DMMHIDE: u32 = 0x00000807;
/// NPPM message number
pub const NPPM_DMMREGASDCKDLG: u32 = 0x00000809;
/// NPPM message number
pub const NPPM_DMMSHOW: u32 = 0x00000806;
/// NPPM message number
pub const NPPM_DMMUPDATEDISPINFO: u32 = 0x00000808;
/// NPPM message number
pub const NPPM_DMMVIEWOTHERTAB: u32 = 0x0000080b;
/// NPPM message number
pub const NPPM_DOCLISTDISABLEEXTCOLUMN: u32 = 0x00000841;
/// NPPM message number
pub const NPPM_DOCLISTDISABLEPATHCOLUMN: u32 = 0x0000084e;
/// NPPM message number
pub const NPPM_DOOPEN: u32 = 0x00000835;
/// NPPM message number
pub const NPPM_ENCODESCI: u32 = 0x00000802;
/// NPPM message number
pub const NPPM_GETAPPDATAPLUGINSALLOWED: u32 = 0x0000083f;
/// NPPM message number
pub const NPPM_GETBOOKMARKID: u32 = 0x00000857;
/// NPPM message number
pub const NPPM_GETBUFFERENCODING: u32 = 0x0000082a;
/// NPPM message number
pub const NPPM_GETBUFFERFORMAT: u32 = 0x0000082c;
/// NPPM message number
pub const NPPM_GETBUFFERIDFROMPOS: u32 = 0x00000823;
/// NPPM message number
pub const NPPM_GETBUFFERLANGTYPE: u32 = 0x00000828;
/// NPPM message number
pub const NPPM_GETCURRENTBUFFERID: u32 = 0x00000824;
/// NPPM message number
pub const NPPM_GETCURRENTCMDLINE: u32 = 0x00000855;
/// NPPM message number
pub const NPPM_GETCURRENTCOLUMN: u32 = 0x00000fc1;
/// NPPM message number
pub const NPPM_GETCURRENTDIRECTORY: u32 = 0x00000fba;
/// NPPM message number
pub const NPPM_GETCURRENTDOCINDEX: u32 = 0x000007ff;
/// NPPM message number
pub const NPPM_GETCURRENTLANGTYPE: u32 = 0x000007ed;
/// NPPM message number
pub const NPPM_GETCURRENTLINE: u32 = 0x00000fc0;
/// NPPM message number
pub const NPPM_GETCURRENTLINESTR: u32 = 0x00000fc4;
/// NPPM message number
pub const NPPM_GETCURRENTMACROSTATUS: u32 = 0x00000852;
/// NPPM message number
pub const NPPM_GETCURRENTNATIVELANGENCODING: u32 = 0x00000837;
/// NPPM message number
pub const NPPM_GETCURRENTSCINTILLA: u32 = 0x000007ec;
/// NPPM message number
pub const NPPM_GETCURRENTVIEW: u32 = 0x00000840;
/// NPPM message number
pub const NPPM_GETCURRENTWORD: u32 = 0x00000fbe;
/// NPPM message number
pub const NPPM_GETDARKMODECOLORS: u32 = 0x00000854;
/// NPPM message number
pub const NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR: u32 = 0x00000843;
/// NPPM message number
pub const NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR: u32 = 0x00000842;
/// NPPM message number
pub const NPPM_GETENABLETHEMETEXTUREFUNC_DEPRECATED: u32 = 0x00000815;
/// NPPM message number
pub const NPPM_GETEXTERNALLEXERAUTOINDENTMODE: u32 = 0x0000084f;
/// NPPM message number
pub const NPPM_GETEXTPART: u32 = 0x00000fbd;
/// NPPM message number
pub const NPPM_GETFILENAME: u32 = 0x00000fbb;
/// NPPM message number
pub const NPPM_GETFILENAMEATCURSOR: u32 = 0x00000fc3;
/// NPPM message number
pub const NPPM_GETFULLCURRENTPATH: u32 = 0x00000fb9;
/// NPPM message number
pub const NPPM_GETFULLPATHFROMBUFFERID: u32 = 0x00000822;
/// NPPM message number
pub const NPPM_GETLANGUAGEDESC: u32 = 0x0000083c;
/// NPPM message number
pub const NPPM_GETLANGUAGENAME: u32 = 0x0000083b;
/// NPPM message number
pub const NPPM_GETLINENUMBERWIDTHMODE: u32 = 0x0000084c;
/// NPPM message number
pub const NPPM_GETMENUHANDLE: u32 = 0x00000801;
/// NPPM message number
pub const NPPM_GETNAMEPART: u32 = 0x00000fbc;
/// NPPM message number
pub const NPPM_GETNATIVELANGFILENAME: u32 = 0x0000085c;
/// NPPM message number
pub const NPPM_GETNBOPENFILES: u32 = 0x000007ef;
/// NPPM message number
pub const NPPM_GETNBSESSIONFILES: u32 = 0x000007f5;
/// NPPM message number
pub const NPPM_GETNBUSERLANG: u32 = 0x000007fe;
/// NPPM message number
pub const NPPM_GETNPPDIRECTORY: u32 = 0x00000fbf;
/// NPPM message number
pub const NPPM_GETNPPFULLFILEPATH: u32 = 0x00000fc2;
/// NPPM message number
pub const NPPM_GETNPPSETTINGSDIRPATH: u32 = 0x0000085f;
/// NPPM message number
pub const NPPM_GETNPPVERSION: u32 = 0x0000081a;
/// NPPM message number
pub const NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED: u32 = 0x000007f9;
/// NPPM message number
pub const NPPM_GETOPENFILENAMESSECOND_DEPRECATED: u32 = 0x000007fa;
/// NPPM message number
pub const NPPM_GETOPENFILENAMES_DEPRECATED: u32 = 0x000007f0;
/// NPPM message number
pub const NPPM_GETPLUGINHOMEPATH: u32 = 0x00000849;
/// NPPM message number
pub const NPPM_GETPLUGINSCONFIGDIR: u32 = 0x00000816;
/// NPPM message number
pub const NPPM_GETPOSFROMBUFFERID: u32 = 0x00000821;
/// NPPM message number
pub const NPPM_GETSESSIONFILES: u32 = 0x000007f6;
/// NPPM message number
pub const NPPM_GETSETTINGSONCLOUDPATH: u32 = 0x0000084a;
/// NPPM message number
pub const NPPM_GETSHORTCUTBYCMDID: u32 = 0x00000834;
/// NPPM message number
pub const NPPM_GETTABCOLORID: u32 = 0x0000085a;
/// NPPM message number
pub const NPPM_GETTOOLBARICONSETCHOICE: u32 = 0x0000085e;
/// NPPM message number
pub const NPPM_GETWINDOWSVERSION: u32 = 0x00000812;
/// NPPM message number
pub const NPPM_HIDEMENU: u32 = 0x00000830;
/// NPPM message number
pub const NPPM_HIDESTATUSBAR: u32 = 0x00000832;
/// NPPM message number
pub const NPPM_HIDETABBAR: u32 = 0x0000081b;
/// NPPM message number
pub const NPPM_HIDETOOLBAR: u32 = 0x0000082e;
/// NPPM message number
pub const NPPM_ISAUTOINDENTON: u32 = 0x00000851;
/// NPPM message number
pub const NPPM_ISDARKMODEENABLED: u32 = 0x00000853;
/// NPPM message number
pub const NPPM_ISDOCLISTSHOWN: u32 = 0x0000083e;
/// NPPM message number
pub const NPPM_ISMENUHIDDEN: u32 = 0x00000831;
/// NPPM message number
pub const NPPM_ISSTATUSBARHIDDEN: u32 = 0x00000833;
/// NPPM message number
pub const NPPM_ISTABBARHIDDEN: u32 = 0x0000081c;
/// NPPM message number
pub const NPPM_ISTOOLBARHIDDEN: u32 = 0x0000082f;
/// NPPM message number
pub const NPPM_LAUNCHFINDINFILESDLG: u32 = 0x00000805;
/// NPPM message number
pub const NPPM_LOADSESSION: u32 = 0x0000080a;
/// NPPM message number
pub const NPPM_MAKECURRENTBUFFERDIRTY: u32 = 0x00000814;
/// NPPM message number
pub const NPPM_MENUCOMMAND: u32 = 0x00000818;
/// NPPM message number
pub const NPPM_MODELESSDIALOG: u32 = 0x000007f4;
/// NPPM message number
pub const NPPM_MSGTOPLUGIN: u32 = 0x00000817;
/// NPPM message number
pub const NPPM_RELOADBUFFERID: u32 = 0x00000825;
/// NPPM message number
pub const NPPM_RELOADFILE: u32 = 0x0000080c;
/// NPPM message number
pub const NPPM_REMOVESHORTCUTBYCMDID: u32 = 0x00000848;
/// NPPM message number
pub const NPPM_SAVEALLFILES: u32 = 0x0000080f;
/// NPPM message number
pub const NPPM_SAVECURRENTFILE: u32 = 0x0000080e;
/// NPPM message number
pub const NPPM_SAVECURRENTFILEAS: u32 = 0x00000836;
/// NPPM message number
pub const NPPM_SAVECURRENTSESSION: u32 = 0x000007f8;
/// NPPM message number
pub const NPPM_SAVEFILE: u32 = 0x00000846;
/// NPPM message number
pub const NPPM_SAVESESSION: u32 = 0x000007f7;
/// NPPM message number
pub const NPPM_SETBUFFERENCODING: u32 = 0x0000082b;
/// NPPM message number
pub const NPPM_SETBUFFERFORMAT: u32 = 0x0000082d;
/// NPPM message number
pub const NPPM_SETBUFFERLANGTYPE: u32 = 0x00000829;
/// NPPM message number
pub const NPPM_SETCURRENTLANGTYPE: u32 = 0x000007ee;
/// NPPM message number
pub const NPPM_SETEDITORBORDEREDGE: u32 = 0x00000845;
/// NPPM message number
pub const NPPM_SETEXTERNALLEXERAUTOINDENTMODE: u32 = 0x00000850;
/// NPPM message number
pub const NPPM_SETLINENUMBERWIDTHMODE: u32 = 0x0000084b;
/// NPPM message number
pub const NPPM_SETMENUITEMCHECK: u32 = 0x00000810;
/// NPPM message number
pub const NPPM_SETSMOOTHFONT: u32 = 0x00000844;
/// NPPM message number
pub const NPPM_SETSTATUSBAR: u32 = 0x00000800;
/// NPPM message number
pub const NPPM_SETUNTITLEDNAME: u32 = 0x0000085b;
/// NPPM message number
pub const NPPM_SHOWDOCLIST: u32 = 0x0000083d;
/// NPPM message number
pub const NPPM_SWITCHTOFILE: u32 = 0x0000080d;
/// NPPM message number
pub const NPPM_TRIGGERTABBARCONTEXTMENU: u32 = 0x00000819;
// NPPN_* application notifications (host -> plugin)
/// NPPN notification code
pub const NPPN_BEFORESHUTDOWN: u32 = 0x000003fb;
/// NPPN notification code
pub const NPPN_BUFFERACTIVATED: u32 = 0x000003f2;
/// NPPN notification code
pub const NPPN_CANCELSHUTDOWN: u32 = 0x000003fc;
/// NPPN notification code
pub const NPPN_CMDLINEPLUGINMSG: u32 = 0x00000404;
/// NPPN notification code
pub const NPPN_DARKMODECHANGED: u32 = 0x00000403;
/// NPPN notification code
pub const NPPN_DOCORDERCHANGED: u32 = 0x000003f9;
/// NPPN notification code
pub const NPPN_EXTERNALLEXERBUFFER: u32 = 0x00000405;
/// NPPN notification code
pub const NPPN_FILEBEFORECLOSE: u32 = 0x000003eb;
/// NPPN notification code
pub const NPPN_FILEBEFOREDELETE: u32 = 0x00000400;
/// NPPN notification code
pub const NPPN_FILEBEFORELOAD: u32 = 0x000003f6;
/// NPPN notification code
pub const NPPN_FILEBEFOREOPEN: u32 = 0x000003ee;
/// NPPN notification code
pub const NPPN_FILEBEFORERENAME: u32 = 0x000003fd;
/// NPPN notification code
pub const NPPN_FILEBEFORESAVE: u32 = 0x000003ef;
/// NPPN notification code
pub const NPPN_FILECLOSED: u32 = 0x000003ed;
/// NPPN notification code
pub const NPPN_FILEDELETED: u32 = 0x00000402;
/// NPPN notification code
pub const NPPN_FILEDELETEFAILED: u32 = 0x00000401;
/// NPPN notification code
pub const NPPN_FILELOADFAILED: u32 = 0x000003f7;
/// NPPN notification code
pub const NPPN_FILEOPENED: u32 = 0x000003ec;
/// NPPN notification code
pub const NPPN_FILERENAMECANCEL: u32 = 0x000003fe;
/// NPPN notification code
pub const NPPN_FILERENAMED: u32 = 0x000003ff;
/// NPPN notification code
pub const NPPN_FILESAVED: u32 = 0x000003f0;
/// NPPN notification code
pub const NPPN_GLOBALMODIFIED: u32 = 0x00000406;
/// NPPN notification code
pub const NPPN_LANGCHANGED: u32 = 0x000003f3;
/// NPPN notification code
pub const NPPN_NATIVELANGCHANGED: u32 = 0x00000407;
/// NPPN notification code
pub const NPPN_READONLYCHANGED: u32 = 0x000003f8;
/// NPPN notification code
pub const NPPN_READY: u32 = 0x000003e9;
/// NPPN notification code
pub const NPPN_SHORTCUTREMAPPED: u32 = 0x000003f5;
/// NPPN notification code
pub const NPPN_SHUTDOWN: u32 = 0x000003f1;
/// NPPN notification code
pub const NPPN_SNAPSHOTDIRTYFILELOADED: u32 = 0x000003fa;
/// NPPN notification code
pub const NPPN_TBMODIFICATION: u32 = 0x000003ea;
/// NPPN notification code
pub const NPPN_TOOLBARICONSETCHANGED: u32 = 0x00000408;
/// NPPN notification code
pub const NPPN_WORDSTYLESUPDATED: u32 = 0x000003f4;
// Docking: containers, flags, DMM_ and DMN_ codes
/// dock container id
pub const CONT_BOTTOM: u32 = 0x00000003;
/// dock container id
pub const CONT_LEFT: u32 = 0x00000000;
/// dock container id
pub const CONT_RIGHT: u32 = 0x00000001;
/// dock container id
pub const CONT_TOP: u32 = 0x00000002;
/// docked-widget style flag
pub const DWS_ADDINFO: u32 = 0x00000004;
/// docked-widget style flag
pub const DWS_DF_CONT_BOTTOM: u32 = 0x30000000;
/// docked-widget style flag
pub const DWS_DF_CONT_LEFT: u32 = 0x00000000;
/// docked-widget style flag
pub const DWS_DF_CONT_RIGHT: u32 = 0x10000000;
/// docked-widget style flag
pub const DWS_DF_CONT_TOP: u32 = 0x20000000;
/// docked-widget style flag
pub const DWS_DF_FLOATING: u32 = 0x80000000;
/// docked-widget style flag
pub const DWS_ICONBAR: u32 = 0x00000002;
/// docked-widget style flag
pub const DWS_ICONTAB: u32 = 0x00000001;
/// docked-widget style flag
pub const DWS_PARAMSALL: u32 = 0x00000007;
/// docked-widget style flag
pub const DWS_USEOWNDARKMODE: u32 = 0x00000008;
/// dock container count
pub const DOCKCONT_MAX: u32 = 0x00000004;
/// DMM docking message
pub const DMM_CANCEL_MOVE: u32 = 0x0000500c;
/// DMM docking message
pub const DMM_CLOSE: u32 = 0x00005001;
/// DMM docking message
pub const DMM_DOCK: u32 = 0x00005002;
/// DMM docking message
pub const DMM_DOCKALL: u32 = 0x00005004;
/// DMM docking message
pub const DMM_DROPDATA: u32 = 0x0000500a;
/// DMM docking message
pub const DMM_FLOAT: u32 = 0x00005003;
/// DMM docking message
pub const DMM_FLOATALL: u32 = 0x00005005;
/// DMM docking message
pub const DMM_LBUTTONUP: u32 = 0x0000500d;
/// DMM docking message
pub const DMM_MOVE: u32 = 0x00005006;
/// DMM docking message
pub const DMM_MOVE_SPLITTER: u32 = 0x0000500b;
/// DMM docking message
pub const DMM_UPDATEDISPINFO: u32 = 0x00005007;
/// DMN docking notification
pub const DMN_CLOSE: u32 = 0x0000041b;
/// DMN docking notification
pub const DMN_DOCK: u32 = 0x0000041c;
/// DMN docking notification
pub const DMN_FLOAT: u32 = 0x0000041d;
/// DMN docking notification
pub const DMN_FLOATDROPPED: u32 = 0x00000420;
/// DMN docking notification
pub const DMN_SWITCHIN: u32 = 0x0000041e;
/// DMN docking notification
pub const DMN_SWITCHOFF: u32 = 0x0000041f;
// LangType (document language ids)
/// Reference entry names are preserved verbatim, so the
/// `non_upper_case_globals` allowance is name fidelity, not style.
#[allow(non_upper_case_globals)]
pub mod lang_type {
    /// LangType L_TEXT
    pub const L_TEXT: u32 = 0x00000000;
    /// LangType L_PHP
    pub const L_PHP: u32 = 0x00000001;
    /// LangType L_C
    pub const L_C: u32 = 0x00000002;
    /// LangType L_CPP
    pub const L_CPP: u32 = 0x00000003;
    /// LangType L_CS
    pub const L_CS: u32 = 0x00000004;
    /// LangType L_OBJC
    pub const L_OBJC: u32 = 0x00000005;
    /// LangType L_JAVA
    pub const L_JAVA: u32 = 0x00000006;
    /// LangType L_RC
    pub const L_RC: u32 = 0x00000007;
    /// LangType L_HTML
    pub const L_HTML: u32 = 0x00000008;
    /// LangType L_XML
    pub const L_XML: u32 = 0x00000009;
    /// LangType L_MAKEFILE
    pub const L_MAKEFILE: u32 = 0x0000000a;
    /// LangType L_PASCAL
    pub const L_PASCAL: u32 = 0x0000000b;
    /// LangType L_BATCH
    pub const L_BATCH: u32 = 0x0000000c;
    /// LangType L_INI
    pub const L_INI: u32 = 0x0000000d;
    /// LangType L_ASCII
    pub const L_ASCII: u32 = 0x0000000e;
    /// LangType L_USER
    pub const L_USER: u32 = 0x0000000f;
    /// LangType L_ASP
    pub const L_ASP: u32 = 0x00000010;
    /// LangType L_SQL
    pub const L_SQL: u32 = 0x00000011;
    /// LangType L_VB
    pub const L_VB: u32 = 0x00000012;
    /// LangType L_JS_EMBEDDED
    pub const L_JS_EMBEDDED: u32 = 0x00000013;
    /// LangType L_CSS
    pub const L_CSS: u32 = 0x00000014;
    /// LangType L_PERL
    pub const L_PERL: u32 = 0x00000015;
    /// LangType L_PYTHON
    pub const L_PYTHON: u32 = 0x00000016;
    /// LangType L_LUA
    pub const L_LUA: u32 = 0x00000017;
    /// LangType L_TEX
    pub const L_TEX: u32 = 0x00000018;
    /// LangType L_FORTRAN
    pub const L_FORTRAN: u32 = 0x00000019;
    /// LangType L_BASH
    pub const L_BASH: u32 = 0x0000001a;
    /// LangType L_FLASH
    pub const L_FLASH: u32 = 0x0000001b;
    /// LangType L_NSIS
    pub const L_NSIS: u32 = 0x0000001c;
    /// LangType L_TCL
    pub const L_TCL: u32 = 0x0000001d;
    /// LangType L_LISP
    pub const L_LISP: u32 = 0x0000001e;
    /// LangType L_SCHEME
    pub const L_SCHEME: u32 = 0x0000001f;
    /// LangType L_ASM
    pub const L_ASM: u32 = 0x00000020;
    /// LangType L_DIFF
    pub const L_DIFF: u32 = 0x00000021;
    /// LangType L_PROPS
    pub const L_PROPS: u32 = 0x00000022;
    /// LangType L_PS
    pub const L_PS: u32 = 0x00000023;
    /// LangType L_RUBY
    pub const L_RUBY: u32 = 0x00000024;
    /// LangType L_SMALLTALK
    pub const L_SMALLTALK: u32 = 0x00000025;
    /// LangType L_VHDL
    pub const L_VHDL: u32 = 0x00000026;
    /// LangType L_KIX
    pub const L_KIX: u32 = 0x00000027;
    /// LangType L_AU3
    pub const L_AU3: u32 = 0x00000028;
    /// LangType L_CAML
    pub const L_CAML: u32 = 0x00000029;
    /// LangType L_ADA
    pub const L_ADA: u32 = 0x0000002a;
    /// LangType L_VERILOG
    pub const L_VERILOG: u32 = 0x0000002b;
    /// LangType L_MATLAB
    pub const L_MATLAB: u32 = 0x0000002c;
    /// LangType L_HASKELL
    pub const L_HASKELL: u32 = 0x0000002d;
    /// LangType L_INNO
    pub const L_INNO: u32 = 0x0000002e;
    /// LangType L_SEARCHRESULT
    pub const L_SEARCHRESULT: u32 = 0x0000002f;
    /// LangType L_CMAKE
    pub const L_CMAKE: u32 = 0x00000030;
    /// LangType L_YAML
    pub const L_YAML: u32 = 0x00000031;
    /// LangType L_COBOL
    pub const L_COBOL: u32 = 0x00000032;
    /// LangType L_GUI4CLI
    pub const L_GUI4CLI: u32 = 0x00000033;
    /// LangType L_D
    pub const L_D: u32 = 0x00000034;
    /// LangType L_POWERSHELL
    pub const L_POWERSHELL: u32 = 0x00000035;
    /// LangType L_R
    pub const L_R: u32 = 0x00000036;
    /// LangType L_JSP
    pub const L_JSP: u32 = 0x00000037;
    /// LangType L_COFFEESCRIPT
    pub const L_COFFEESCRIPT: u32 = 0x00000038;
    /// LangType L_JSON
    pub const L_JSON: u32 = 0x00000039;
    /// LangType L_JAVASCRIPT
    pub const L_JAVASCRIPT: u32 = 0x0000003a;
    /// LangType L_FORTRAN_77
    pub const L_FORTRAN_77: u32 = 0x0000003b;
    /// LangType L_BAANC
    pub const L_BAANC: u32 = 0x0000003c;
    /// LangType L_SREC
    pub const L_SREC: u32 = 0x0000003d;
    /// LangType L_IHEX
    pub const L_IHEX: u32 = 0x0000003e;
    /// LangType L_TEHEX
    pub const L_TEHEX: u32 = 0x0000003f;
    /// LangType L_SWIFT
    pub const L_SWIFT: u32 = 0x00000040;
    /// LangType L_ASN1
    pub const L_ASN1: u32 = 0x00000041;
    /// LangType L_AVS
    pub const L_AVS: u32 = 0x00000042;
    /// LangType L_BLITZBASIC
    pub const L_BLITZBASIC: u32 = 0x00000043;
    /// LangType L_PUREBASIC
    pub const L_PUREBASIC: u32 = 0x00000044;
    /// LangType L_FREEBASIC
    pub const L_FREEBASIC: u32 = 0x00000045;
    /// LangType L_CSOUND
    pub const L_CSOUND: u32 = 0x00000046;
    /// LangType L_ERLANG
    pub const L_ERLANG: u32 = 0x00000047;
    /// LangType L_ESCRIPT
    pub const L_ESCRIPT: u32 = 0x00000048;
    /// LangType L_FORTH
    pub const L_FORTH: u32 = 0x00000049;
    /// LangType L_LATEX
    pub const L_LATEX: u32 = 0x0000004a;
    /// LangType L_MMIXAL
    pub const L_MMIXAL: u32 = 0x0000004b;
    /// LangType L_NIM
    pub const L_NIM: u32 = 0x0000004c;
    /// LangType L_NNCRONTAB
    pub const L_NNCRONTAB: u32 = 0x0000004d;
    /// LangType L_OSCRIPT
    pub const L_OSCRIPT: u32 = 0x0000004e;
    /// LangType L_REBOL
    pub const L_REBOL: u32 = 0x0000004f;
    /// LangType L_REGISTRY
    pub const L_REGISTRY: u32 = 0x00000050;
    /// LangType L_RUST
    pub const L_RUST: u32 = 0x00000051;
    /// LangType L_SPICE
    pub const L_SPICE: u32 = 0x00000052;
    /// LangType L_TXT2TAGS
    pub const L_TXT2TAGS: u32 = 0x00000053;
    /// LangType L_VISUALPROLOG
    pub const L_VISUALPROLOG: u32 = 0x00000054;
    /// LangType L_TYPESCRIPT
    pub const L_TYPESCRIPT: u32 = 0x00000055;
    /// LangType L_JSON5
    pub const L_JSON5: u32 = 0x00000056;
    /// LangType L_MSSQL
    pub const L_MSSQL: u32 = 0x00000057;
    /// LangType L_GDSCRIPT
    pub const L_GDSCRIPT: u32 = 0x00000058;
    /// LangType L_HOLLYWOOD
    pub const L_HOLLYWOOD: u32 = 0x00000059;
    /// LangType L_GOLANG
    pub const L_GOLANG: u32 = 0x0000005a;
    /// LangType L_RAKU
    pub const L_RAKU: u32 = 0x0000005b;
    /// LangType L_TOML
    pub const L_TOML: u32 = 0x0000005c;
    /// LangType L_SAS
    pub const L_SAS: u32 = 0x0000005d;
    /// LangType L_ERRORLIST
    pub const L_ERRORLIST: u32 = 0x0000005e;
    /// LangType L_ESCSEQ
    pub const L_ESCSEQ: u32 = 0x0000005f;
    /// LangType L_STTXT
    pub const L_STTXT: u32 = 0x00000060;
    /// LangType L_EXTERNAL
    pub const L_EXTERNAL: u32 = 0x00000061;
}

// winVer (Windows version ids)
/// Reference entry names are preserved verbatim, so the
/// `non_upper_case_globals` allowance is name fidelity, not style.
#[allow(non_upper_case_globals)]
pub mod win_ver {
    /// winVer WV_UNKNOWN
    pub const WV_UNKNOWN: u32 = 0x00000000;
    /// winVer WV_WIN32S
    pub const WV_WIN32S: u32 = 0x00000001;
    /// winVer WV_95
    pub const WV_95: u32 = 0x00000002;
    /// winVer WV_98
    pub const WV_98: u32 = 0x00000003;
    /// winVer WV_ME
    pub const WV_ME: u32 = 0x00000004;
    /// winVer WV_NT
    pub const WV_NT: u32 = 0x00000005;
    /// winVer WV_W2K
    pub const WV_W2K: u32 = 0x00000006;
    /// winVer WV_XP
    pub const WV_XP: u32 = 0x00000007;
    /// winVer WV_S2003
    pub const WV_S2003: u32 = 0x00000008;
    /// winVer WV_XPX64
    pub const WV_XPX64: u32 = 0x00000009;
    /// winVer WV_VISTA
    pub const WV_VISTA: u32 = 0x0000000a;
    /// winVer WV_WIN7
    pub const WV_WIN7: u32 = 0x0000000b;
    /// winVer WV_WIN8
    pub const WV_WIN8: u32 = 0x0000000c;
    /// winVer WV_WIN81
    pub const WV_WIN81: u32 = 0x0000000d;
    /// winVer WV_WIN10
    pub const WV_WIN10: u32 = 0x0000000e;
    /// winVer WV_WIN11
    pub const WV_WIN11: u32 = 0x0000000f;
}

// Platform (process architecture ids)
/// Reference entry names are preserved verbatim, so the
/// `non_upper_case_globals` allowance is name fidelity, not style.
#[allow(non_upper_case_globals)]
pub mod platform {
    /// Platform PF_UNKNOWN
    pub const PF_UNKNOWN: u32 = 0x00000000;
    /// Platform PF_X86
    pub const PF_X86: u32 = 0x00000001;
    /// Platform PF_X64
    pub const PF_X64: u32 = 0x00000002;
    /// Platform PF_IA64
    pub const PF_IA64: u32 = 0x00000003;
    /// Platform PF_ARM64
    pub const PF_ARM64: u32 = 0x00000004;
}

// UniMode (buffer encodings)
/// Reference entry names are preserved verbatim, so the
/// `non_upper_case_globals` allowance is name fidelity, not style.
#[allow(non_upper_case_globals)]
pub mod uni_mode {
    /// UniMode uni8Bit
    pub const uni8Bit: u32 = 0x00000000;
    /// UniMode uniUTF8
    pub const uniUTF8: u32 = 0x00000001;
    /// UniMode uni16BE
    pub const uni16BE: u32 = 0x00000002;
    /// UniMode uni16LE
    pub const uni16LE: u32 = 0x00000003;
    /// UniMode uniUTF8_NoBOM
    pub const uniUTF8_NoBOM: u32 = 0x00000004;
    /// UniMode uni7Bit
    pub const uni7Bit: u32 = 0x00000005;
    /// UniMode uni16BE_NoBOM
    pub const uni16BE_NoBOM: u32 = 0x00000006;
    /// UniMode uni16LE_NoBOM
    pub const uni16LE_NoBOM: u32 = 0x00000007;
    /// UniMode uniEnd
    pub const uniEnd: u32 = 0x00000008;
}

// EolType (buffer line-ending formats)
/// Reference entry names are preserved verbatim, so the
/// `non_upper_case_globals` allowance is name fidelity, not style.
#[allow(non_upper_case_globals)]
pub mod eol_type {
    /// EolType windows
    pub const windows: u32 = 0x00000000;
    /// EolType macos
    pub const macos: u32 = 0x00000001;
    /// EolType unix
    pub const unix: u32 = 0x00000002;
    /// EolType unknown
    pub const unknown: u32 = 0x00000003;
    /// EolType osdefault
    pub const osdefault: u32 = 0x00000000;
}

// SC_MOD_* modification flags and SC_UPDATE_* bits
/// SC_MOD_ modification flag
pub const SC_MOD_BEFOREDELETE: u32 = 0x00000800;
/// SC_MOD_ modification flag
pub const SC_MOD_BEFOREINSERT: u32 = 0x00000400;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEANNOTATION: u32 = 0x00020000;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEEOLANNOTATION: u32 = 0x00400000;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEFOLD: u32 = 0x00000008;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEINDICATOR: u32 = 0x00004000;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGELINESTATE: u32 = 0x00008000;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEMARGIN: u32 = 0x00010000;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGEMARKER: u32 = 0x00000200;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGESTYLE: u32 = 0x00000004;
/// SC_MOD_ modification flag
pub const SC_MOD_CHANGETABSTOPS: u32 = 0x00200000;
/// SC_MOD_ modification flag
pub const SC_MOD_CONTAINER: u32 = 0x00040000;
/// SC_MOD_ modification flag
pub const SC_MOD_DELETETEXT: u32 = 0x00000002;
/// SC_MOD_ modification flag
pub const SC_MOD_INSERTCHECK: u32 = 0x00100000;
/// SC_MOD_ modification flag
pub const SC_MOD_INSERTTEXT: u32 = 0x00000001;
/// SC_MOD_ modification flag
pub const SC_MOD_LEXERSTATE: u32 = 0x00080000;
/// SC_MOD_ modification flag
pub const SC_MOD_NONE: u32 = 0x00000000;
/// SC_PERFORMED_USER
pub const SC_PERFORMED_USER: u32 = 0x00000010;
/// SC_PERFORMED_UNDO
pub const SC_PERFORMED_UNDO: u32 = 0x00000020;
/// SC_PERFORMED_REDO
pub const SC_PERFORMED_REDO: u32 = 0x00000040;
/// SC_UPDATE_ bit
pub const SC_UPDATE_CONTENT: u32 = 0x00000001;
/// SC_UPDATE_ bit
pub const SC_UPDATE_H_SCROLL: u32 = 0x00000008;
/// SC_UPDATE_ bit
pub const SC_UPDATE_LINE_COUNT: u32 = 0x00000020;
/// SC_UPDATE_ bit
pub const SC_UPDATE_NONE: u32 = 0x00000000;
/// SC_UPDATE_ bit
pub const SC_UPDATE_SELECTION: u32 = 0x00000002;
/// SC_UPDATE_ bit
pub const SC_UPDATE_TEXT: u32 = 0x00000010;
/// SC_UPDATE_ bit
pub const SC_UPDATE_V_SCROLL: u32 = 0x00000004;
/// SC_MODEVENTMASKALL
pub const SC_MODEVENTMASKALL: u32 = 0x007fffff;
// SCN_* editor notification codes and SCEN_* focus codes
/// SCN notification code
pub const SCN_AUTOCCANCELLED: u32 = 0x000007e9;
/// SCN notification code
pub const SCN_AUTOCCHARDELETED: u32 = 0x000007ea;
/// SCN notification code
pub const SCN_AUTOCCOMPLETED: u32 = 0x000007ee;
/// SCN notification code
pub const SCN_AUTOCSELECTION: u32 = 0x000007e6;
/// SCN notification code
pub const SCN_AUTOCSELECTIONCHANGE: u32 = 0x000007f0;
/// SCN notification code
pub const SCN_CALLTIPCLICK: u32 = 0x000007e5;
/// SCN notification code
pub const SCN_CHARADDED: u32 = 0x000007d1;
/// SCN notification code
pub const SCN_DOUBLECLICK: u32 = 0x000007d6;
/// SCN notification code
pub const SCN_DWELLEND: u32 = 0x000007e1;
/// SCN notification code
pub const SCN_DWELLSTART: u32 = 0x000007e0;
/// SCN notification code
pub const SCN_FOCUSIN: u32 = 0x000007ec;
/// SCN notification code
pub const SCN_FOCUSOUT: u32 = 0x000007ed;
/// SCN notification code
pub const SCN_HOTSPOTCLICK: u32 = 0x000007e3;
/// SCN notification code
pub const SCN_HOTSPOTDOUBLECLICK: u32 = 0x000007e4;
/// SCN notification code
pub const SCN_HOTSPOTRELEASECLICK: u32 = 0x000007eb;
/// SCN notification code
pub const SCN_INDICATORCLICK: u32 = 0x000007e7;
/// SCN notification code
pub const SCN_INDICATORRELEASE: u32 = 0x000007e8;
/// SCN notification code
pub const SCN_KEY: u32 = 0x000007d5;
/// SCN notification code
pub const SCN_MACRORECORD: u32 = 0x000007d9;
/// SCN notification code
pub const SCN_MARGINCLICK: u32 = 0x000007da;
/// SCN notification code
pub const SCN_MARGINRIGHTCLICK: u32 = 0x000007ef;
/// SCN notification code
pub const SCN_MODIFIED: u32 = 0x000007d8;
/// SCN notification code
pub const SCN_MODIFYATTEMPTRO: u32 = 0x000007d4;
/// SCN notification code
pub const SCN_NEEDSHOWN: u32 = 0x000007db;
/// SCN notification code
pub const SCN_PAINTED: u32 = 0x000007dd;
/// SCN notification code
pub const SCN_SAVEPOINTLEFT: u32 = 0x000007d3;
/// SCN notification code
pub const SCN_SAVEPOINTREACHED: u32 = 0x000007d2;
/// SCN notification code
pub const SCN_STYLENEEDED: u32 = 0x000007d0;
/// SCN notification code
pub const SCN_UPDATEUI: u32 = 0x000007d7;
/// SCN notification code
pub const SCN_URIDROPPED: u32 = 0x000007df;
/// SCN notification code
pub const SCN_USERLISTSELECTION: u32 = 0x000007de;
/// SCN notification code
pub const SCN_ZOOM: u32 = 0x000007e2;
/// SCEN_CHANGE
pub const SCEN_CHANGE: u32 = 0x00000300;
/// SCEN_SETFOCUS
pub const SCEN_SETFOCUS: u32 = 0x00000200;
/// SCEN_KILLFOCUS
pub const SCEN_KILLFOCUS: u32 = 0x00000100;
// SCMOD_* keyboard modifiers for SCN_KEY/SCN_DOUBLECLICK
/// SCMOD_ modifier flag
pub const SCMOD_ALT: u32 = 0x00000004;
/// SCMOD_ modifier flag
pub const SCMOD_CTRL: u32 = 0x00000002;
/// SCMOD_ modifier flag
pub const SCMOD_META: u32 = 0x00000010;
/// SCMOD_ modifier flag
pub const SCMOD_NORM: u32 = 0x00000000;
/// SCMOD_ modifier flag
pub const SCMOD_SHIFT: u32 = 0x00000001;
/// SCMOD_ modifier flag
pub const SCMOD_SUPER: u32 = 0x00000008;
