#!/usr/bin/env python3
"""Generate differential test fixtures by running the original C++ Lexilla
implementation (via tools/reference_dump.cpp) over a battery of test
documents, and write the expected style/level output into the repository so
`cargo test` can verify the Rust port byte-for-byte without a C++ toolchain.

Usage:
    generate_fixtures.py <lexilla-reference-dir> <scintilla-include-dir> <repo-root>

The reference sources are the bundled reference snapshots of the classic C++ lexer library.
"""

import os
import subprocess
import sys
import tempfile



HTML_KW = "a abbr acronym address applet area b base basefont bdo big blockquote body br button caption center cite code col colgroup dd del dfn dir div dl dt em fieldset font form frame frameset h1 h2 h3 h4 h5 h6 head hr html i iframe img input ins kbd label legend li link map menu meta noframes noscript object ol optgroup option p param pre q s samp script select small span strike strong style sub sup table tbody td textarea tfoot th thead title tr tt u ul var xml"
JS_KW = "abstract boolean break byte case catch char class const continue debugger default delete do double else enum export extends false final finally float for function goto if implements import in instanceof int interface long native new null private protected public return short static super switch synchronized this throw throws transient true try typeof var void volatile while with"
VB_KW = "and as boolean byref byte byval call case class const dim do double each else elseif empty end error execute exit explicit false for function get global goto if impl in integer is let loop me mod new next not nothing null object on option optional or private property public randomize redim rem resume select set share single static step stop string sub this to true type until variant wend while with"
PY_KW = "and assert break class continue def del elif else except exec finally for from global if import in is lambda not or pass print raise return try while yield"
PHP_KW = "and array as break case catch class clone const continue declare default do echo else elseif empty enddeclare endfor endforeach endif endswitch endwhile extends false final for foreach function global if implements include include_once instanceof interface isset list new old_function or print private protected public require require_once return static switch throw true try unset use var while xor"
SGML_KW = "doctype element entity attlist notation include ignore cdata ndata system public idref idrefs name names nmtoken nmtokens number numbers nutoken nutokens entity ententities"

PERL_KW = (
    "and cmp do each else elsif eq eval for foreach function ge gt if key keys last le local "
    "lt map my ne next no not or our package print printf redo require return reverse say scalar "
    "sort split sub switch try unless until use while xor __DATA__ __END__")

RUST_KW1 = "as break const continue crate else enum extern false fn impl in let loop match mod move mut pub ref return self Self static struct trait true type unsafe use where while async await dyn"
RUST_KW2 = "bool char f32 f64 i8 i16 i32 i64 isize str u8 u16 u32 u64 usize"
RUST_KW3 = "box extern internal override union"

# Ruby host keywords (bundled Notepad++ langs.model.xml "ruby" language).
RUBY_KW = ("ARGF ARGV BEGIN END ENV FALSE DATA NIL RUBY_PATCHLEVEL RUBY_PLATFORM RUBY_RELEASE_DATE RUBY_VERSION PLATFORM RELEASE_DATE STDERR STDIN STDOUT TOPLEVEL_BINDING TRUE __ENCODING__ __END__ __FILE__ __LINE__ alias and begin break case class def defined? do else elsif end ensure false for if in module next nil not or raise redo rescue retry return self super then true undef unless until when while yield")

# BibTeX entry names (upstream LexBibTeX.cxx comment list).
BIBTEX_ENTRIES = ("article book booklet conference inbook incollection inproceedings "
                  "manual mastersthesis misc phdthesis proceedings techreport unpublished "
                  "string url")

# Inno Setup host keywords (bundled Notepad++ langs.model.xml "inno" language).
INNO_SECTIONS = "setup types tasks files dirs icons runs uninstallrun code custommessages messages components ini registry installdelete uninstalldelete langoptions languages"
INNO_KEYWORDS = ("name appname appvername appversion defaultdirname defaultgroupname uncompressed "
                 "compression solidcompression output outputbasefilename outputdir "
                 "setupiconfile setupsourcedir setupoutputdir appid appcopyright appmutex "
                 "defaultuserename defaultusername defaultuserorg org userpage license "
                 "licensepage infobeforepage infopage passwordpage password donotuseprivileges "
                 "useprivileges requiredprivileges privilegesrequired overridesrequired "
                 "allownocancel allowrootdirectory allowrootinstall allowuncpath "
                 "appenddefaultdirname appenddefaultgroupname appcomments appcontact "
                 "appsupportphone appupdatesurl appreadmefile disabledirpage enabledirpage "
                 "disableprogramgrouppage disablefinishedpage disablestartmenuwait "
                 "enablestartupmenupage uninstallable createappdir createuninstallregkey "
                 "updateuninstalllogappname installmode defaultdirnamelabel "
                 "defaultgroupnamelabel direxistswarning allownetworkdrive "
                 "allowrootdirectory nomaindircheck dia_spins minversion onlybelowversion "
                 "minwincdver onlybelowversion langoptions readonly defaultislanguagename "
                 "dialogfont dialogfontsize dialogfontstandardheight titlefont "
                 "titlefontsize titlefontcolor welcomefont welcomefontsize "
                 "welcomefontcolor copyrightfont copyrightfontsize copyrightfontcolor "
                 "merge duplicate overwrite compare timestampstring")
INNO_PARAMETERS = "components description extradicomments extensions types flags filename external size fontinstall charset"
INNO_PREPROC = ("define dim elif else endif error include includetextexpr if ifdefined "
                "insert macro pragma subprocess undef")
INNO_PASCAL = ("and begin break case const continue div do downto else end exit false "
               "for function goto if label mod nil not of or procedure repeat set "
               "shl shr string then to true try until uses var while with")
INNO_USER = "initializewizard curstepchanged setupclose nextbuttonclick cancelbuttonclick shouldskippage deactivateprevpage activatepage"

# SML host keywords (bundled Notepad++ langs.model.xml "sml" language).
SML_KW = "abstype and andalso as case datatype do else end exception fn fun functor handle if in infix infixr let local nonfix of op open orelse raise rec sharing sig signature struct type val while with withtype"
SML_KW2 = "Abs Bool Char Int List Real String TextIO Word"
SML_KW3 = "map foldr app rev"

# MetaPost keywords (upstream style configuration; the interface selects
# which list styles commands and which styles extras).
MP_KW_METAPOST = ("begingroup end " "def vardef primary secondary tertiarylet "
                  "if fi else elseif for forsufixes step until endfor forever "
                  "exitif setup report drawingImage")
MP_KW_METAFUN = "loadmodule report drawingImage"

# GAP host keywords (bundled Notepad++ langs.model.xml "gap" language).
GAP_KW1 = "and break continue do elif else end fi for function if in mod not od or repeat return until while"
GAP_KW2 = "Add ABSENCE ASYMMETRY ASP Association"


# Assembly host keywords (bundled Notepad++ langs.model.xml "asm" language).
ASM_CPU = ("aaa aad aam aas adc add and call cbw cdqe clc cld cli cmc cmp cmps cmpsb cmpsw cwd daa das dec div esc hlt idiv imul in inc int into iret ja jae jb jbe jc jcxz je jg jge jl jle jmp jna jnae jnb jnbe jnc jne jng jnge jnl jnle jno jnp jns jnz jo jp jpe jpo js jz lahf lds lea les lods lodsb lodsw loop loope loopew loopne loopnew loopnz loopnzw loopw loopz loopzw mov movabs movs movsb movsw mul neg nop not " "or out pop popf push pushf rcl rcr ret retf retn rol ror sahf sal sar sbb scas scasb scasw shl shr stc std sti stos stosb stosw sub test wait xchg xlat xlatb xor bound enter ins insb insw leave outs outsb outsw popa pusha pushw arpl lar lsl sgdt sidt sldt smsw str verr verw clts lgdt lidt lldt lmsw ltr bsf bsr bt btc btr bts cdq cmpsd cwde insd iretd iretdf iretf jecxz lfs lgs lodsd loopd looped loopned loopnzd loopzd lss movsd movsx movsxd movzx " "outsd popad popfd pushad pushd pushfd scasd seta setae setb setbe setc sete setg setge setl setle setna setnae setnb setnbe setnc setne setng setnge setnl setnle setno setnp setns setnz seto setp setpe setpo sets setz shld shrd stosd bswap cmpxchg invd invlpg wbinvd xadd lock rep repe repne repnz repz cflush cpuid emms femms cmovo cmovno cmovb cmovc cmovnae cmovae cmovnb cmovnc cmove cmovz cmovne cmovnz cmovbe cmovna cmova cmovnbe cmovs cmovns cmovp cmovpe cmovnp cmovpo cmovl cmovnge cmovge cmovnl cmovle cmovng cmovg cmovnle cmpxchg486 cmpxchg8b loadall loadall286 ""ibts icebp int1 int3 int01 int03 iretw popaw popfw pushaw pushfw rdmsr rdpmc rdshr rdtsc rsdc rsldt rsm rsts salc smi smint smintold svdc svldt svts syscall sysenter sysexit sysret ud0 ud1 ud2 umov xbts wrmsr wrshr")
ASM_FPU = ("f2xm1 fabs fadd faddp fbld fbstp fchs fclex fcom fcomp fcompp fdecstp fdisi fdiv fdivp fdivr fdivrp feni ffree fiadd ficom ficomp fidiv fidivr fild fimul fincstp finit fist fistp fisub fisubr fld fld1 fldcw fldenv fldenvw fldl2e fldl2t fldlg2 fldln2 fldpi fldz fmul fmulp fnclex fndisi fneni fninit fnop fnsave fnsavew fnstcw fnstenv fnstenvw fnstsw fpatan fprem fptan frndint frstor frstorw fsave fsavew fscale fsqrt fst fstcw fstenv fstenvw fstp fstsw fsub fsubp fsubr fsubrp ftst fwait fxam fxch fxtract fyl2x fyl2xp1 fsetpm fcos fldenvd fnsaved fnstenvd fprem1 frstord ""fsaved fsin fsincos fstenvd fucom fucomp fucompp fcomi fcomip ffreep fcmovb fcmove fcmovbe fcmovu fcmovnb fcmovne fcmovnbe fcmovnu")
ASM_REG = ("ah al ax bh bl bp bx ch cl cr0 cr2 cr3 cr4 cs cx dh di dl dr0 dr1 dr2 dr3 dr6 dr7 ds dx eax ebp ebx ecx edi edx es esi esp fs gs rax rbx rcx rdx rdi rsi rbp rsp r8 r9 r10 r11 r12 r13 r14 r15 r8d r9d r10d r11d r12d r13d r14d r15d r8w r9w r10w r11w r12w r13w r14w r15w r8b r9b r10b r11b r12b r13b r14b r15b si sp ss st tr3 tr4 tr5 tr6 tr7 st0 st1 st2 st3 ""st4 st5 st6 st7 mm0 mm1 mm2 mm3 mm4 mm5 mm6 mm7 xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 xmm8 xmm9 xmm10 xmm11 xmm12 xmm13 xmm14 xmm15")
ASM_DIR = (".186 .286 .286c .286p .287 .386 .386c .386p .387 .486 .486p .8086 .8087 .alpha .break .code .const .continue .cref .data .data? .dosseg .else .elseif .endif .endsw .endw .err .err1 .err2 .errb .errdef .errdif .errdifi .erre .erridn .erridni .errnb .errndef .errnz .exit .fardata .fardata? .if .lall .lfcond .list .listall .listif .listmacro .listmacroall .model .no87 .nocref .nolist .nolistif .nolistmacro .radix .repeat .sall .seq .sfcond .stack .startup .switch .tfcond .type .until .untilcxz .while .xall .xcref .xlist alias align assume begin catstr comm comment db dd df dosseg dq dt dup dw echo else " "elseif elseif1 elseif2 elseifb elseifdef elseifdif elseifdifi elseife elseifidn elseifidni elseifnb elseifndef end endif endm endp ends eq equ even exitm extern externdef extrn for forc ge goto group gt high highword if if1 if2 ifb ifdef ifdif ifdifi ife ifidn ifidni ifnb ifndef include includelib instr invoke irp irpc label le length lengthof local low lowword lroffset lt macro mask mod .msfloat name ne offset opattr option org %out page popcontext proc proto ptr public purge pushcontext record repeat rept seg segment short size sizeof sizestr struc struct substr " "subtitle subttl textequ this title type typedef union while width resb resw resd resq rest incbin times %define %idefine %xdefine %xidefine %undef %assign %iassign %strlen %substr %macro %imacro %endmacro %rotate %if %elif %else %endif %ifdef %ifndef %elifdef %elifndef %ifmacro %ifnmacro %elifmacro %elifnmacro %ifctk %ifnctk %elifctk %elifnctk %ifidn %ifnidn %elifidn %elifnidn %ifidni %ifnidni %elifidni %elifnidni %ifid %ifnid %elifid %elifnid %ifstr %ifnstr %elifstr %elifnstr %ifnum %ifnnum %elifnum %elifnnum %error %rep %endrep %exitrep %include %push %pop %repl endstruc istruc at iend alignb %arg %stacksize %local %line bits use16 use32 section absolute global common ""cpu import export")
ASM_DIROPERAND = ("$ ? @b @f addr basic byte c carry? dword far far16 fortran fword near near16 overflow? parity? pascal qword real4 real8 real10 sbyte sdword sign? stdcall sword syscall tbyte vararg word zero? flat near32 far32 abs all assumes at casemap common compact cpu dotname emulator epilogue error export expr16 expr32 farstack forceframe huge language large listing ljmp loadds m510 medium memory nearstack nodotname noemulator nokeyword noljmp nom510 none nonunique nooldmacros nooldstructs noreadonly noscoped nosignextend nothing notpublic oldmacros oldstructs os_dos para private prologue radix readonly req scoped setif2 smallstack tiny ""use16 use32 uses a16 a32 o16 o32 nosplit $$ seq wrt small .text .data .bss %0 %1 %2 %3 %4 %5 %6 %7 %8 %9")
ASM_EXT = ("addpd addps addsd addss andpd andps andnpd andnps cmpeqpd cmpltpd cmplepd cmpunordpd cmpnepd cmpnltpd cmpnlepd cmpordpd cmpeqps cmpltps cmpleps cmpunordps cmpneps cmpnltps cmpnleps cmpordps cmpeqsd cmpltsd cmplesd cmpunordsd cmpnesd cmpnltsd cmpnlesd cmpordsd cmpeqss cmpltss cmpless cmpunordss cmpness cmpnltss cmpnless cmpordss comisd comiss cvtdq2pd cvtdq2ps cvtpd2dq cvtpd2pi cvtpd2ps cvtpi2pd cvtpi2ps cvtps2dq cvtps2pd cvtps2pi cvtss2sd cvtss2si cvtsd2si cvtsd2ss cvtsi2sd cvtsi2ss cvttpd2dq cvttpd2pi cvttps2dq cvttps2pi cvttsd2si cvttss2si divpd divps divsd divss fxrstor fxsave ldmxscr lfence mfence maskmovdqu maskmovdq maxpd maxps paxsd maxss minpd minps minsd minss movapd movaps movdq2q movdqa movdqu movhlps movhpd " "movhps movd movq movlhps movlpd movlps movmskpd movmskps movntdq movnti movntpd movntps movntq movq2dq movsd movss movupd movups mulpd mulps mulsd mulss orpd orps packssdw packsswb packuswb paddb paddsb paddw paddsw paddd paddsiw paddq paddusb paddusw pand pandn pause paveb pavgb pavgw pavgusb pdistib pextrw pcmpeqb pcmpeqw pcmpeqd pcmpgtb pcmpgtw pcmpgtd pf2id pf2iw pfacc pfadd pfcmpeq pfcmpge pfcmpgt pfmax pfmin pfmul pmachriw pmaddwd pmagw pmaxsw pmaxub pminsw pminub pmovmskb pmulhrwc pmulhriw pmulhrwa pmulhuw pmulhw pmullw pmuludq pmvzb pmvnzb pmvlzb pmvgezb pfnacc pfpnacc por prefetch prefetchw prefetchnta prefetcht0 prefetcht1 prefetcht2 pfrcp ""pfrcpit1 pfrcpit2 pfrsqit1 pfrsqrt pfsub pfsubr pi2fd pinsrw psadbw pshufd pshufhw pshuflw pshufw psllw pslld psllq pslldq psraw psrad psrlw psrld psrlq psrldq psubb psubw psubd psubq psubsb psubsw psubusb psubusw psubsiw pswapd punpckhbw punpckhwd punpckhdq punpckhqdq punpcklbw punpcklwd punpckldq punpcklqdq pxor rcpps rcpss rsqrtps rsqrtss sfence shufpd shufps sqrtpd sqrtps sqrtsd sqrtss stmxcsr subpd subps subsd subss ucomisd ucomiss unpckhpd unpckhps unpcklpd unpcklps xorpd xorps")
ASM_FOLDSTART = (".if .switch begin proc")
ASM_FOLDEND = (".endif .endsw end endp")




# Csound host keywords (bundled Notepad++ langs.model.xml "csound" language).
CSOUND_OPCODE = ("a i db in or zr Add Dec Div Inc Mul Sub abs and cos dam dec div exp fin fof fog inh ino inq ins int inx inz lfo log mac mod mul not out pan pow rms rnd shl sin sqr sub sum tab tan tb0 tb1 tb2 tb3 tb4 tb5 tb6 tb7 tb8 tb9 urd vco xin xor zar zaw zir ziw zkr zkw adsr babo buzz cent clip comb cosh diff divz fini fink fmb3 fof2 fold fout frac ftsr gain goto in32 inch init line " "maca moog mute nrpn outc outh outo outq outs outx outz peak port pset pvoc rand seed sinh sqrt stix tabw tanh tb10 tb11 tb12 tb13 tb14 tb15 tone vadd vco2 vdiv vexp vibr vmap vmul vpow wrap xout xyin zacl zarg zawm ziwm zkcl zkwm FLbox FLjoy FLrun adsyn ampdb atone birnd bqrez butbp butbr buthp butlp clear ctrl7 dbamp dconv delay dumpk endin endop event expon fouti foutk ftgen ftlen gauss gbuzz grain guiro igoto ihold instr integ kgoto limit linen log10 loopg loopl lpf18 madsr max_k metro " "noise nsamp oscil out32 outch outic outkc outq1 outq2 outq3 outq4 outs1 outs2 pareq pitch pluck portk print pvadd randh randi rbjeq readk reson rezzy rnd31 scans scanu sense space tab_i table tbvcf tempo timek times tival tonek tonex vaddv vbap4 vbap8 vbapz vcomb vcopy vdecr vdivv veloc vexpv vibes vincr vmult voice vport vpowv vpvoc vsubv vwrap wgbow xadsr zamod zkmod FLhide FLkeyb FLknob FLpack FLshow FLtabs FLtext active adsynt alpass areson atonek atonex bamboo bbcutm bbcuts biquad cabasa cauchy cggoto cigoto ckgoto clfilt cngoto convle cosinv cpsoct cpspch " "cpstun cpuprc cross2 crunch ctrl14 ctrl21 delay1 delayk delayr delayw deltap denorm diskin dumpk2 dumpk3 dumpk4 envlpx expseg filesr fiopen fmbell follow foscil foutir ftlen2 ftload ftmorf ftsave grain2 grain3 harmon hrtfer initc7 interp jitter linenr lineto linseg locsig loopge loople lorenz loscil lowres lpread lpslot mandel mandol mclock mdelay midic7 midiin midion mirror moscil mpulse mrtmsg mxadsr nlfilt noteon notnum ntrpol octave octcps octpch opcode oscbnk oscil1 oscil3 oscili osciln oscils oscilx outiat outipb outipc outkat outkpb outkpc pchoct phasor planet poscil printk prints pvread pvsftr pvsftw random readk2 " "readk3 readk4 reinit resonk resonr resonx resony resonz reverb rigoto s16b14 s32b14 sekere sfload sfplay shaker sininv spat3d spdist spsend strset table3 tablei tablew tabw_i taninv tigoto timout turnon upsamp vbap16 vcella vco2ft vdel_k vdelay vlimit vmultv vrandh vrandi wgclar xscans xscanu FLcolor FLcount FLgroup FLlabel FLpanel FLvalue aftouch ampdbfs ampmidi aresonk balance bexprnd biquada changed clockon cps2pch cpsmidi cpstmid cpstuni cpsxpch dbfsamp dcblock deltap3 deltapi deltapn deltapx dispfft display envlpxr exprand expsega expsegr filelen filter2 flanger fmmetal fmrhode fmvoice follow2 foscili fprints ftchnls ftloadk ftlptim ftsavek gogobel granule hilbert " "initc14 initc21 invalue jitter2 jspline linrand linsegr locsend logbtwo loopseg loscil3 lowresx lphasor lposcil lpreson lpshold marimba massign midic14 midic21 midichn midion2 midiout moogvcf noteoff nreverb nstrnum octmidi oscil1i outic14 outipat outkc14 outkpat pcauchy pchbend pchmidi phaser1 phaser2 pinkish poisson polyaft poscil3 printk2 printks product pvcross pvsanal pvsinfo pvsynth randomh randomi release repluck reverb2 rspline rtclock seqtime sfilist sfinstr sfplay3 sfplaym sfplist slider8 sndwarp soundin spat3di spat3dt specsum streson tableiw tablekt tableng tablera tablewa taninv2 tempest tlineto transeg trigger trigseq trirand turnoff unirand valpass vco2ift vdelay3 vdelayk vdelayx vexpseg vibrato " "vlinseg vlowres vmirror waveset weibull wgbrass wgflute wgpluck wguide1 wguide2 xtratim zakinit FLbutton FLcolor2 FLprintk FLroller FLscroll FLsetBox FLsetVal FLslider FLupdate betarand butterbp butterbr butterhp butterlp chanctrl clockoff convolve cpsmidib ctrlinit cuserrnd deltapxw distort1 downsamp duserrnd filepeak fmpercfl fmwurlie fprintks hsboscil lowpass2 lpfreson lpinterp lposcil3 maxalloc midictrl multitap nestedap octmidib oscilikt outvalue pchmidib powoftwo prealloc pvinterp pvsadsyn pvscross pvsfread pvsmaska rireturn samphold schedule semitone sensekey setksmps sfinstr3 sfinstrm sfplay3m sfpreset slider16 slider32 slider64 slider8f soundout specaddm specdiff specdisp specfilt spechist specptrk specscal spectrum sprintks subinstr svfilter tablegpw tableikt tablemix tableseg " "tablewkt tablexkt tb0_init tb1_init tb2_init tb3_init tb4_init tb5_init tb6_init tb7_init tb8_init tb9_init tempoval vco2init vdelayxq vdelayxs vdelayxw vecdelay wgpluck2 wterrain xscanmap zfilter2 FLbutBank FLgetsnap FLpackEnd FLprintk2 FLsetFont FLsetSize FLsetText FLsetsnap FLslidBnk FLtabsEnd dripwater eventname ktableseg noteondur osciliktp oscilikts pgmassign phasorbnk pitchamdf pvbufread readclock sandpaper scantable schedwhen sfinstr3m sfpassign slider16f slider32f slider64f sndwarpst soundoutc soundouts tablecopy tableigpw tableimix tablexseg tb10_init tb11_init tb12_init tb13_init tb14_init tb15_init timeinstk timeinsts vbap4move vbap8move vbapzmove vdelayxwq vdelayxws xscansmap FLgroupEnd FLloadsnap FLpack_end FLpanelEnd FLsavesnap FLsetAlign FLsetColor FLsetVal_i FLtabs_end filenchnls noteondur2 scanhammer schedkwhen tableicopy tambourine vbap16move vbaplsinit wgbowedbar ""FLgroup_end FLpanel_end FLscrollEnd FLsetColor2 mididefault midinoteoff sleighbells FLscroll_end subinstrinit FLsetPosition FLsetTextSize FLsetTextType midinoteoncps midinoteonkey midinoteonoct midinoteonpch midipitchbend schedwhenname FLsetTextColor schedkwhenname midicontrolchange midiprogramchange midipolyaftertouch midichannelaftertouch")
CSOUND_HEADER = ("sr kr ar ksmps nchnls")


# ASN.1 host keywords (bundled Notepad++ langs.model.xml "asn1" language).
ASN1_KW = ("ACCESS AGENT AUGMENTS BEGIN BITS CAPABILITIES CHOICE COMPLIANCE CONTACT CONVENTION DEFINITIONS DEFVAL DESCRIPTION DISPLAY END ENTERPRISE EXPORTS FALSE FROM GROUP GROUPS HINT IDENTITY IMPLIED IMPORTS INCLUDES INDEX INFO LAST MANDATORY MAX MIN MODULE NOTATION NOTIFICATION NULL OBJECTS OBJECT-TYPE OF ORGANIZATION PRODUCT RELEASE REFERENCE REQUIRES REVISION SEQUENCE SIZE STATUS SUPPORTS SYNTAX TEXTUAL TRAP TYPE TRAP-TYPE UPDATED VALUE VARIABLES VARIATION WRITE")
ASN1_ATTR = ("accessible create current deprecated for mandatory not notify not-accessible obsolete only optional read read-only read-write write")
ASN1_DESC = ("ABSENT ANY APPLICATION BIT BOOLEAN BY COMPONENT COMPONENTS DEFAULT DEFINED ENUMERATED EXPLICIT EXTERNAL IMPLICIT INIFINITY MAX MIN MINUS OPTIONAL PRESENT PRIVATE REAL SET TAGS TRUE")
ASN1_TYPES = ("Counter Counter32 Counter64 DisplayString Gauge Gauge32 IDENTIFIER INTEGER Integer32 IpAddress NetworkAddress NsapAddress OBJECT OCTET Opaque PhysAddress STRING TimeTicks UInteger32 UNITS Unsigned32")



# AviSynth host keywords (bundled Notepad++ langs.model.xml "avs" language) and Eiffel keywords.
AVS_KW = ("true false return global")
AVS_FILTERS = ("addborders alignedsplice amplify amplifydb animate applyrange assumebff assumefieldbased assumefps assumeframebased assumesamplerate assumescaledfps assumetff audiodub audiodubex avifilesource avisource bicubicresize bilinearresize blackmanresize blackness blankclip blur bob cache changefps colorbars colorkeymask coloryuv compare complementparity conditionalfilter conditionalreader convertaudio convertaudioto16bit convertaudioto24bit convertaudioto32bit convertaudioto8bit convertaudiotofloat convertbacktoyuy2 convertfps converttobackyuy2 converttomono converttorgb converttorgb24 converttorgb32 converttoy8 converttoyv16 converttoyv24 converttoyv411 converttoyuy2 converttoyv12 crop cropbottom delayaudio deleteframe dissolve distributor doubleweave duplicateframe ensurevbrmp3sync fadein fadein0 fadein2 fadeio fadeio0 fadeio2 fadeout fadeout0 fadeout2 fixbrokenchromaupsampling fixluminance fliphorizontal flipvertical frameevaluate freezeframe gaussresize generalconvolution getchannel getchannels getmtmode getparity grayscale greyscale histogram horizontalreduceby2 imagereader imagesource imagewriter info " "interleave internalcache internalcachemt invert killaudio killvideo lanczos4resize lanczosresize layer letterbox levels limiter loop mask maskhs max merge mergeargb mergechannels mergechroma mergeluma mergergb messageclip min mixaudio monotostereo normalize null opendmlsource overlay peculiarblend pointresize pulldown reduceby2 resampleaudio resetmask reverse rgbadjust scriptclip segmentedavisource segmenteddirectshowsource selecteven selectevery selectodd selectrangeevery separatefields setmtmode sharpen showalpha showblue showfiveversions showframenumber showgreen showred showsmpte showtime sincresize skewrows spatialsoften spline16resize spline36resize spline64resize ssrc stackhorizontal stackvertical subtitle subtract supereq swapfields swapuv temporalsoften timestretch tone trim turn180 turnleft turnright tweak unalignedsplice utoy utoy8 version verticalreduceby2 vtoy vtoy8 wavsource weave writefile writefileend writefileif ""writefilestart ytouv")
AVS_PLUGINS = ("addgrain addgrainc agc_hdragc analyzelogo animeivtc asharp audiograph autocrop autoyuy2 avsrecursion awarpsharp bassaudiosource bicublinresize bifrost binarize blendfields blindpp blockbuster bordercontrol cfielddiff cframediff chromashift cnr2 colormatrix combmask contra convolution3d convolution3dyv12 dctfilter ddcc deblendlogo deblock deblock_qed decimate decomb dedup deen deflate degrainmedian depan depanestimate depaninterleave depanscenes depanstabilize descratch despot dfttest dgbob dgsource directshowsource distancefunction dss2 dup dupmc edeen edgemask ediupsizer eedi2 eedi3 eedi3_rpow2 expand faerydust fastbicubicresize fastbilinearresize fastediupsizer dedgemask fdecimate ffaudiosource ffdshow ffindex ffmpegsource ffmpegsource2 fft3dfilter fft3dgpu ffvideosource fielddeinterlace fielddiff fillmargins fity2uv fity2u fity2v fitu2y fitv2y fluxsmooth fluxsmoothst fluxsmootht framediff framenumber frfun3b frfun7 " "gicocu golddust gradfun2db grapesmoother greedyhma grid guavacomb hqdn3d hybridfupp hysteresymask ibob improvesceneswitch inflate inpand inpaintlogo interframe interlacedresize interlacedwarpedresize interleaved2planar iscombed iscombedt iscombedtivtc kerneldeint leakkernelbob leakkerneldeint limitedsharpen limitedsharpenfaster logic lsfmod lumafilter lumayv12 manalyse maskeddeinterlace maskedmerge maskedmix mblockfps mcompensate mctemporaldenoise mctemporaldenoisepp mdegrain1 mdegrain2 mdegrain3 mdepan medianblur mergehints mflow mflowblur mflowfps mflowinter minblur mipsmooth mmask moderatesharpen monitorfilter motionmask mpasource mpeg2source mrecalculate mscdetection msharpen mshow msmooth msu_fieldshiftfixer msu_frc msuper mt mt_adddiff mt_average mt_binarize mt_circle mt_clamp mt_convolution mt_deflate mt_diamond mt_edge mt_ellipse mt_expand mt_freeellipse mt_freelosange mt_freerectangle mt_hysteresis mt_infix mt_inflate mt_inpand mt_invert mt_logic mt_losange mt_lut mt_lutf mt_luts " "mt_lutspa mt_lutsx mt_lutxy mt_lutxyz mt_makediff mt_mappedblur mt_merge mt_motion mt_polish mt_rectangle mt_square mti mtsource multidecimate mvanalyse mvblockfps mvchangecompensate mvcompensate mvdegrain1 mvdegrain2 mvdegrain3 mvdenoise mvdepan mvflow mvflowblur mvflowfps mvflowfps2 mvflowinter mvincrease mvmask mvrecalculate mvscdetection mvshow nicac3source nicdtssource niclpcmsource nicmpasource nicmpg123source nnedi nnedi2 nnedi2_rpow2 nnedi3 nnedi3_rpow2 nomosmooth overlaymask peachsmoother pixiedust planar2interleaved qtgmc qtinput rawavsource rawsource reduceflicker reinterpolate411 removedirt removedust removegrain removegrainhd removetemporalgrain repair requestlinear reversefielddominance rgb3dlut rgdeinterlace rgsdeinterlace rgblut rotate sangnom seesaw sharpen2 showchannels showcombedtivtc smartdecimate smartdeinterlace smdegrain smoothdeinterlace smoothuv soothess soxfilter spacedust sshiq ssim ssiq stmedianfilter t3dlut tanisotropic tbilateral tcanny tcomb tcombmask ""tcpserver tcpsource tdecimate tdeint tedgemask telecide temporalcleaner temporalrepair temporalsmoother tfieldblank tfm tisophote tivtc tmaskblank tmaskedmerge tmaskedmerge3 tmm tmonitor tnlmeans tomsmocomp toon textsub ttempsmooth ttempsmoothf tunsharp unblock uncomb undot unfilter unsharpmask vaguedenoiser variableblur verticalcleaner videoscope vinverse vobsub vqmcalc warpedresize warpsharp xsharpen yadif yadifmod yuy2lut yv12convolution yv12interlacedreduceby2 yv12interlacedselecttopfields yv12layer yv12lut yv12lutxy yv12substract yv12torgb24 yv12toyuy2")
AVS_FUNCS = ("abs apply assert bool ceil chr clip continueddenominator continuednumerator cos default defined eval averagechromau averagechromav averageluma chromaudifference chromavdifference lumadifference exist exp findstr float floor frac hexvalue import int isbool isclip isfloat isint isstring lcase leftstr load_stdcall_plugin loadcplugin loadplugin loadvfapiplugin loadvirtualdubplugin log midstr muldiv nop opt_allowfloataudio opt_avipadscanlines opt_dwchannelmask opt_usewaveextensible opt_vdubplanarhack pi pow rand revstr rightstr round scriptdir scriptfile scriptname select setmemorymax setplanarlegacyalignment rgbdifference rgbdifferencefromprevious rgbdifferencetonext udifferencefromprevious udifferencetonext setworkingdir sign sin spline sqrt string strlen time ucase undefined value versionnumber versionstring uplanemax uplanemedian uplanemin uplaneminmaxdifference vdifferencefromprevious vdifferencetonext vplanemax vplanemedian vplanemin vplaneminmaxdifference ydifferencefromprevious ""ydifferencetonext yplanemax yplanemedian yplanemin yplaneminmaxdifference")
AVS_CLIPPROPS = ("audiobits audiochannels audiolength audiolengthf audiorate framecount framerate frameratedenominator frameratenumerator getleftchannel getrightchannel hasaudio hasvideo height isaudiofloat isaudioint isfieldbased isframebased isinterleaved isplanar isrgb isrgb24 isrgb32 isyuv isyuy2 isyv12 width")
AVS_USER = ("myfilter myfunc")
EIFFEL_KW1 = ("agent alias all and as assign check class convert create debug deferred detachable do else elseif end ensure expanded export extended feature from frozen if implies inspect invariant like local loop not note obsolete old once or precursor redefinition rename require rescue retry select separate some then tuple undefine unique until variant xor Void Result Current")

# Spice / MMIXAL / KiXtart / nnCrontab host keywords (bundled N++ langs.model.xml).
SPICE_KW = ("ac alias alter alterparam append askvalues assertvalid autoscale break compose copy copytodoc dc delete destroy destroyvec diff display disto dowhile echo else end errorstop fftinit filter foreach fourier freqtotime function functionundef goto homecursors if isdisplayed label let linearize listing load loadaccumulator makelabel movelabel makesmithplot movecursorleft movecursorright msgbox nameplot newplot nextparam noise nopoints op plot plotf plotref poly print printcursors printevent printname printplot printstatus printtext printtol printunits printval printvector pwl pz quit removesmithplot rename repeat resume rotate runs rusage save sendplot sendscript sens set setcursor setdoc setlabel setlabeltype setmargins setnthtrigger setunits ""setvec setparam setplot setquery setscaletype settracecolor settracestyle setsource settrigger setvec setxlimits setylimits show showmod sort status step stop switch tf timetofreq timetowave tran unalias unlet unset unalterparam update version view wavefilter wavetotime where while write")
SPICE_KW2 = ("abs askvalue atan average ceil cos db differentiate differentiatex exp finalvalue floor getcursorx getcursory getcursory0 getcursory1 getparam im ln initialvalue integrate integratex interpolate isdef isdisplayed j log length mag, max maxscale mean meanpts min minscale nextplot nextvector norm operatingpoint ph phase phaseextend pk_pk pos pulse re rms rmspts rnd sameplot sin sqrt stddev stddevpts tan tfall tolerance trise unitvec vector")
SPICE_KW3 = ("param nodeset include options dcconv subckt ends model")
MMIX_OPS = ("2ADDU 4ADDU 8ADDU 16ADDU ADD ADDU AND ANDNH ANDNL ANDNMH ANDNML BDIF BEV BN BNN BNP BNZ BOD BP BSPEC BYTE BZ CMP CMPU CSEV CSN CSNN CSNP CSNZ CSOD CSP CSWAP CSZ DIV DIVU ESPEC EXPR FADD FCMP FCMPE FDIV FEQL FEQLE FIX FIXU FLOT FLOTU FMUL FREM FSQRT FSUB FUN FUNE GET GETA GO GREG I_BIT INCH INCL INCMH INCML IS JMP LDA LDB LDBU LDHT LDO LDOU LDSF LDT LDTU LDUNC LDVTS LDW LDWU LOC LOCAL MOR MUL MULU MUX MXOR NAND NEG NEGU NNIX NOR NXOR ""O_BIT OCTA ODIF OR ORH ORL ORMH ORML ORN PBEV PBN PBNN PBNP PBNZ PBOD PBP PBZ POP PREFIX PREGO PRELD PREST PUSHGO PUSHJ PUT RESUME SAVE SET SETH SETL SETMH SETML SFLOT SFLOTU SL SLU SR SRU STB STBU STCO STHT STO STOU STSF STT STTU STUNC STW STWU SUB SUBU SWYM SYNC SYNCD TDIF TETRA TRAP TRIP UNSAVE WDIF WYDEXOR ZSEV ZSN ZSNN ZSNP ZSNZ ZSOD ZSP ZSZ")
MMIX_REGS = ("rA rB rC rD rE rF rG rH rI rJ rK rL rM rN rO rP rQ rR rS rT rU rV rW rX rY rZ rBB rTT rWW rXX rYY rZZ")
MMIX_SYMS = ("@ Text_Segment Data_Segment Pool_Segment Stack_Segment StdErr StdIn StdOut Fopen Fclose Fread Fwrite Fgets Fputs Fgetws Fputws Ftell Fseek TextRead TextWrite BinaryRead BinaryWrite BinaryReadWrite")
KIX_KW = ("? and beep big break call cd cls color cookie1 copy debug del dim display do until exit flushkb for each next function endfunction get gets global go gosub goto if else endif md or password play quit rd redim return run select case endselect set setl setm settime shell sleep small use while loop")
KIX_FUNCS = ("abs addkey addprinterconnection addprogramgroup addprogramitem asc ascan at backupeventlog box cdbl chr cint cleareventlog close comparefiletimes createobject cstr dectohex delkey delprinterconnection delprogramgroup delprogramitem deltree delvalue dir enumgroup enumipinfo enumkey enumlocalgroup enumvalue execute exist existkey expandenvironmentvars fix formatnumber freefilehandle getdiskspace getfileattr getfilesize getfiletime getfileversion getobject iif ingroup instr instrrev int isdeclared join kbhit keyexist lcase left len loadhive loadkey logevent logoff ltrim memorysize messagebox open readline readprofilestring readtype readvalue redirectoutput right rnd round rtrim savekey sendkeys sendmessage setascii setconsole setdefaultprinter setfileattr setfocus setoption setsystemstate settitle setwallpaper showprogramgroup shutdown sidtoname split srnd ""substr trim ubound ucase unloadhive val vartype vartypename writeline writeprofilestring writevalue")
KIX_MACROS = ("address build color comment cpu crlf csd curdir date day domain dos error fullname homedir homedrive homeshr hostname inwin ipaddress0 ipaddress1 ipaddress2 ipaddress3 kix lanroot ldomain ldrive lm logonmode longhomedir lserver maxpwage mdayno mhz monthno month msecs pid primarygroup priv productsuite producttype pwage ras result rserver scriptdir scriptexe scriptname serror sid site startdir syslang ticks time userid userlang wdayno wksta wuserid ydayno year")
NCRON_SECT = ("AGAIN ALLOT AND Action BEGIN CASE COMPARE CONSTANT CREATE DO Days ELSE ENDCASE ENDOF EVAL-SUBST EVALUATE FALSE Hours I IF LEAVE LOOP Minutes Months NOT OF OFF ON OR PAD REPEAT Rule SET THEN TRUE Time UNTIL VALUE VARIABLE WHILE WeekDays Years")

MSSQL_KW_STATEMENTS = ("action add all alter and any as asc authorization backup begin between break browse bulk by cascade case check checkpoint close clustered coalesce collate column commit committed compute confirm constraint contains containstable continue controlrow convert create cross current current_date current_time current_timestamp current_user cursor database dbcc deallocate declare default delete deny desc disable disk distinct distributed double drop dummy dump else enable end errlvl errorexit escape except exec execute exists exit fetch file fillfactor floppy for foreign forward_only freetext freetexttable from full function go goto grant group having holdlock identity identity_insert identitycol if in index inner insert instead intersect into is isolation join key kill left level like lineno load mirrorexit move national no nocheck nocount nonclustered norecovery not nounload null nullif of off offsets on once only open opendatasource openquery openrowset option or order outer output over percent perm permanent pipe plan precision prepare primary print privileges proc procedure processexit public raiserror read readtext read_only reconfigure recovery references repeatable replication restore restrict return returns revoke right rollback rowcount rowguidcol rule save schema select serializable session_user set setuser shutdown some statistics stats system_user table tape temp temporary textsize then to top tran transaction trigger truncate tsequal uncommitted union unique update updatetext use user values varying view waitfor when where while with work writetext")

MSSQL_KW_DATA_TYPES = ("bigint binary bit char character datetime dec decimal float image int integer money nchar ntext numeric nvarchar real smalldatetime smallint smallmoney sql_variant sysname text timestamp tinyint uniqueidentifier varbinary varchar")

MSSQL_KW_SYSTABLES = ("deleted inserted sysallocations sysalternates sysaltfiles syscacheobjects syscharsets syscolumns syscomments sysconfigures sysconstraints syscurconfigs syscursorcolumns syscursorrefs syscursors syscursortables sysdatabases sysdepends sysdevices sysfilegroups sysfiles sysfiles1 sysforeignkeys sysfulltextcatalogs sysindexes sysindexkeys syslanguages syslockinfo syslocks syslogins sysmembers sysmessages sysobjects sysoledbusers sysperfinfo syspermissions sysprocesses sysprotects sysreferences sysremote_catalogs sysremote_column_privileges sysremote_columns sysremote_foreign_keys sysremote_indexes sysremote_primary_keys sysremote_provider_types sysremote_schemata sysremote_statistics sysremote_table_privileges sysremote_tables sysremote_views sysremotelogins syssegments sysservers systypes sysusers sysxlogins")

MSSQL_KW_GLOBAL_VARIABLES = ("connections cpu_busy cursor_rows datefirst dbts error fetch_status identity idle io_busy langid language lock_timeout max_connections max_precision nestlevel options pack_received pack_sent packet_errors procid remserver rowcount servername servicename spid textsize timetickstotal_errors total_read total_write trancount version")

MSSQL_KW_FUNCTIONS = ("abs acos app_name approx_count_distinct ascii asin atan atn2 avg binary_checksum case cast ceiling char charindex checksum checksum_agg choose coalesce collationproperty col_length col_name columns_updated columnproperty convert cos cot count count_big current_timestamp current_user cursor_status databaseproperty databasepropertyex datalength dateadd datediff datediff_big datefromparts datename datepart datetime2fromparts datetimefromparts datetimeoffsetfromparts day db_id db_name degrees difference eomonth exp file_id file_name filegroup_id filegroup_name filegroupproperty fileproperty floor fn_dblog fn_escapecmdshellsymbols fn_escapecmdshellsymbolsremovequotes fn_generateparameterpattern fn_get_sql fn_getpersistedservernamecasevariation fn_helpcollations fn_chariswhitespace fn_isreplmergeagent fn_listextendedproperty fn_msfulltext fn_msgensqescstr fn_mssharedversion fn_removeparameterwithargument fn_repladjustcolumnmap fn_replbitstringtoint fn_replcomposepublicationsnapshotfolder fn_replgenerateshorterfilenameprefix fn_replgetagentcommandlinefromjobid fn_replgetbinary8lodword fn_replinttobitstring fn_replmakestringliteral fn_replprepadbinary8 fn_replquotename fn_replrotr fn_repltrimleadingzerosinhexstr fn_repluniquename fn_serverid fn_servershareddrives fn_skipparameterargument fn_sqlvarbasetostr fn_trace_geteventinfo fn_trace_getfilterinfo fn_trace_getinfo fn_trace_gettable fn_updateparameterwithargument fn_varbintohexstr fn_varbintohexsubstring fn_virtualfilestats fn_virtualservernodes formatmessage fulltextcatalogproperty fulltextserviceproperty getansinull getdate getutcdate grouping has_dbaccess host_id host_name ident_current ident_incr ident_seed iif index_col indexkey_property indexproperty is_member is_srvrolemember isdate isnull isnumeric left len log log10 lower ltrim max min month nchar newid nullif object_id object_name objectproperty openjson parse parsename patindex permissions pi power quotename radians rand replace replicate reverse right round rowcount_big rtrim scope_identity serverproperty sessionproperty session_user sign sin smalldatetimefromparts soundex space sqare sql_variant_property sqrt stats_date stdev stdevp str string_agg string_split stuff substring sum suser_sid suser_sname system_user tan timefromparts try_cast try_convert try_parse typeproperty unicode upper user_id user_name var varp year")

MSSQL_KW_STORED_PROCEDURES = ("ms_sqlctrs_users sp_activedirectory_obj sp_activedirectory_scp sp_activedirectory_start sp_add_agent_parameter sp_add_agent_profile sp_add_data_file_recover_suspect_db sp_add_datatype_mapping sp_add_file_recover_suspect_db sp_add_log_file_recover_suspect_db sp_add_server_sortinfo sp_add_server_sortinfo75 sp_addalias sp_addapprole sp_addarticle sp_adddistpublisher sp_adddistributiondb sp_adddistributor sp_addextendedproc sp_addextendedproperty sp_addgroup sp_addlinkedserver sp_addlinkedsrvlogin sp_addlogin sp_addmergealternatepublisher sp_addmergearticle sp_addmergefilter sp_addmergepublication sp_addmergepullsubscription sp_addmergepullsubscription_agent sp_addmergesubscription sp_addmessage sp_addpublication sp_addpublication_snapshot sp_addpublisher sp_addpullsubscription sp_addpullsubscription_agent sp_addqueued_artinfo sp_addremotelogin sp_addrole sp_addrolemember sp_addscriptexec sp_addserver sp_addsrvrolemember sp_addsubscriber sp_addsubscriber_schedule sp_addsubscription sp_addsynctriggers sp_addtabletocontents sp_addtype sp_addumpdevice sp_adduser sp_adjustpublisheridentityrange sp_altermessage sp_approlepassword sp_article_validation sp_articlecolumn sp_articlefilter sp_articlesynctranprocs sp_articleview sp_attach_db sp_attach_single_file_db sp_attachsubscription sp_autostats sp_bcp_dbcmptlevel sp_bindefault sp_bindrule sp_bindsession sp_blockcnt sp_browsemergesnapshotfolder sp_browsesnapshotfolder sp_catalogs sp_catalogs_rowset sp_certify_removable sp_cleanupdbreplication sp_cleanupwebtask sp_column_privileges sp_column_privileges_ex sp_column_privileges_rowset sp_columns sp_columns_ex sp_columns_rowset sp_configure sp_convertwebtasks sp_copymergesnapshot sp_copysnapshot sp_copysubscription sp_create_removable sp_createmergepalrole sp_createorphan sp_createstats sp_cursor sp_cursor_list sp_cursorclose sp_cursorexecute sp_cursorfetch sp_cursoropen sp_cursoroption sp_cursorprepare sp_cursorprepexec sp_cursorunprepare sp_cycle_errorlog sp_databases sp_datatype_info sp_db_upgrade sp_dbcmptlevel sp_dbfixedrolepermission sp_dboption sp_dbremove sp_ddopen sp_defaultdb sp_defaultlanguage sp_deletemergeconflictrow sp_denylogin sp_depends sp_describe_cursor sp_describe_cursor_columns sp_describe_cursor_tables sp_detach_db sp_disableagentoffload sp_diskdefault sp_distcounters sp_drop_agent_parameter sp_drop_agent_profile sp_dropalias sp_dropanonymousagent sp_dropapprole sp_droparticle sp_dropdevice sp_dropdistpublisher sp_dropdistributiondb sp_dropdistributor sp_dropextendedproc sp_dropextendedproperty sp_dropgroup sp_droplinkedsrvlogin sp_droplogin sp_dropmergealternatepublisher sp_dropmergearticle sp_dropmergefilter sp_dropmergepublication sp_dropmergepullsubscription sp_dropmergesubscription sp_dropmessage sp_droporphans sp_droppublication sp_droppublisher sp_droppullsubscription sp_dropremotelogin sp_droprole sp_droprolemember sp_dropserver sp_dropsrvrolemember sp_dropsubscriber sp_dropsubscription sp_droptype sp_dropuser sp_dropwebtask sp_dsninfo sp_enableagentoffload sp_enum_oledb_providers sp_enumcodepages sp_enumcustomresolvers sp_enumdsn sp_enumerrorlogs sp_enumfullsubscribers sp_enumoledbdatasources sp_eventlog sp_execresultset sp_execute sp_executesql sp_expired_subscription_cleanup sp_fallback_ms_sel_fb_svr sp_fetchshowcmdsinput sp_fixindex sp_fkeys sp_foreign_keys_rowset sp_foreignkeys sp_fulltext_catalog sp_fulltext_column sp_fulltext_database sp_fulltext_getdata sp_fulltext_service sp_fulltext_table sp_generate_agent_parameter sp_generatefilters sp_get_distributor sp_getagentoffloadinfo sp_getapplock sp_getarticlepkcolbitmap sp_getbindtoken sp_getmbcscharlen sp_getmergedeletetype sp_getqueuedarticlesynctraninfo sp_getqueuedrows sp_getschemalock sp_getsqlqueueversion sp_getsubscriptiondtspackagename sp_gettypestring sp_grant_publication_access sp_grantdbaccess sp_grantlogin sp_help sp_help_agent_default sp_help_agent_parameter sp_help_agent_profile sp_help_datatype_mapping sp_help_fulltext_catalogs sp_help_fulltext_catalogs_cursor sp_help_fulltext_columns sp_help_fulltext_columns_cursor sp_help_fulltext_tables sp_help_fulltext_tables_cursor sp_help_publication_access sp_help_revlogin sp_helpallowmerge_publication sp_helparticle sp_helparticlecolumns sp_helparticledts sp_helpconstraint sp_helpdb sp_helpdbfixedrole sp_helpdevice sp_helpdistpublisher sp_helpdistributiondb sp_helpdistributor sp_helpdistributor_properties sp_helpextendedproc sp_helpfile sp_helpfilegroup sp_helpgroup sp_helpindex sp_helplanguage sp_helplinkedsrvlogin sp_helplog sp_helplogins sp_helpmergealternatepublisher sp_helpmergearticle sp_helpmergearticlecolumn sp_helpmergearticleconflicts sp_helpmergecleanupwait sp_helpmergeconflictrows sp_helpmergedeleteconflictrows sp_helpmergefilter sp_helpmergepublication sp_helpmergepullsubscription sp_helpmergesubscription sp_helpntgroup sp_helppublication sp_helppublicationsync sp_helppullsubscription sp_helpremotelogin sp_helpreplfailovermode sp_helpreplicationdb sp_helpreplicationdboption sp_helpreplicationoption sp_helprole sp_helprolemember sp_helprotect sp_helpserver sp_helpsort sp_helpsql sp_helpsrvrole sp_helpsrvrolemember sp_helpstats sp_helpsubscriberinfo sp_helpsubscription sp_helpsubscription_properties sp_helptext sp_helptrigger sp_helpuser sp_hexadecimal sp_change_agent_parameter sp_change_agent_profile sp_change_subscription_properties sp_change_users_login sp_changearticle sp_changedbowner sp_changedistpublisher sp_changedistributiondb sp_changedistributor_password sp_changedistributor_property sp_changegroup sp_changemergearticle sp_changemergefilter sp_changemergepublication sp_changemergepullsubscription sp_changemergesubscription sp_changeobjectowner sp_changepublication sp_changesubscriber sp_changesubscriber_schedule sp_changesubscription sp_changesubscriptiondtsinfo sp_changesubstatus sp_check_constbytable_rowset sp_check_constraints_rowset sp_check_for_sync_trigger sp_check_publication_access sp_check_removable sp_check_removable_sysusers sp_check_sync_trigger sp_checknames sp_indexes sp_indexes_rowset sp_indexoption sp_invalidate_textptr sp_isarticlecolbitset sp_ismbcsleadbyte sp_ivindexhasnullcols sp_link_publication sp_linkedservers sp_linkedservers_rowset sp_lock sp_logdevice sp_makewebtask sp_marksubscriptionvalidation sp_mergearticlecolumn sp_mergecleanupmetadata sp_mergecompletecleanup sp_mergedummyupdate sp_mergemetadataretentioncleanup sp_mergepreparecleanup sp_mergesubscription_cleanup sp_monitor sp_ms_marksystemobject sp_ms_replication_installed sp_ms_upd_sysobj_category sp_msacquireheadofqueuelock sp_msacquireserverresourcefordynamicsnapshot sp_msacquireslotlock sp_msactivate_auto_sub sp_msadd_compensating_cmd sp_msadd_distributor_alerts_and_responses sp_msadd_mergereplcommand sp_msadd_repl_job sp_msaddanonymousreplica sp_msaddexecarticle sp_msaddguidcolumn sp_msaddguidindex sp_msaddinitialarticle sp_msaddinitialpublication sp_msaddinitialschemaarticle sp_msaddinitialsubscription sp_msaddlogin_implicit_ntlogin sp_msaddmergedynamicsnapshotjob sp_msaddmergepub_snapshot sp_msaddmergeschemaarticle sp_msaddmergetriggers sp_msaddoffloadparameter sp_msaddpub_snapshot sp_msaddpubtocontents sp_msaddschemaarticle sp_msaddupdatetrigger sp_msadduser_implicit_ntlogin sp_msadjustmergeidentity sp_msagent_access_check sp_msalreadyhavegeneration sp_msareallcolumnscomputed sp_msarticlecleanup sp_msarticlecol sp_msarticlecolstatus sp_msbelongs sp_msbumpupcomplevel sp_mscleanup_conflict sp_mscleanup_conflict_table sp_mscleanup_metadata sp_mscleanup_publication_adinfo sp_mscleanup_zeroartnick_genhistory sp_mscleanupdynsnapshotvws sp_mscleanupforpullreinit sp_mscleanupmergepublisher sp_mscleanupmergepublisherdb sp_mscleanuptask sp_msclearcolumnbit sp_mscompletecleanup sp_mscomputearticlescreationorder sp_mscomputemergearticlescreationorder sp_mscomputemergeunresolvedrefs sp_mscomputeunresolvedrefs sp_mscontractsubsnb sp_mscopyregvalue sp_mscopyscriptfile sp_mscopysnapshot sp_mscreate_dist_tables sp_mscreate_distributor_tables sp_mscreate_mergesystables sp_mscreate_pub_tables sp_mscreate_replication_checkup_agent sp_mscreate_replication_status_table sp_mscreate_sub_tables sp_mscreatebeforetable sp_mscreatedupkeyupdatequery sp_mscreateglobalreplica sp_mscreateretry sp_msdbuseraccess sp_msdbuserpriv sp_msdefer_check sp_msdelete_specifiedcontents sp_msdeletecontents sp_msdeletepushagent sp_msdeleteretry sp_msdeletetranconflictrow sp_msdelgenzero sp_msdelrow sp_msdelsubrows sp_msdelsubrowsbatch sp_msdependencies sp_msdoesfilterhaveparent sp_msdrop_6x_replication_agent sp_msdrop_distributor_alerts_and_responses sp_msdrop_expired_mergesubscription sp_msdrop_expired_subscription sp_msdrop_mergesystables sp_msdrop_object sp_msdrop_pub_tables sp_msdrop_replcom sp_msdrop_repltran sp_msdrop_rladmin sp_msdrop_rlcore sp_msdrop_rlrecon sp_msdroparticleconstraints sp_msdroparticleprocs sp_msdroparticletombstones sp_msdroparticletriggers sp_msdropconstraints sp_msdropdynsnapshotvws sp_msdropfkreferencingarticle sp_msdropmergedynamicsnapshotjob sp_msdropmergepub_snapshot sp_msdropretry sp_msdroptemptable sp_msdummyupdate sp_msenum_misc_agents sp_msenum_replication_agents sp_msenum_replication_job sp_msenum_replqueues sp_msenum_replsqlqueues sp_msenum3rdpartypublications sp_msenumallpublications sp_msenumallsubscriptions sp_msenumcolumns sp_msenumdeletesmetadata sp_msenumgenerations sp_msenumchanges sp_msenummergepublications sp_msenumpartialdeletes sp_msenumpartialchanges sp_msenumpubreferences sp_msenumreplicas sp_msenumretries sp_msenumschemachange sp_msenumschemachange_70 sp_msenumschemachange_80 sp_msenumschemachange_80sp3 sp_msenumsubscriptions sp_msenumthirdpartypublicationvendornames sp_msenumtranpublications sp_msestimatemergesnapshotworkload sp_msestimatesnapshotworkload sp_msevalsubscriberinfo sp_msexclause sp_msexpandbelongs sp_msexpandnotbelongs sp_msexpandsubsnb sp_msexternalfkreferences sp_msfetchidentityrange sp_msfillupmissingcols sp_msfilterclause sp_msfix_6x_tasks sp_msfixlineageversions sp_msfixupagentoffloadinfo sp_msfixupaltsnapshotfolder sp_msfixupbeforeimagetables sp_msfixupdistributorinfo sp_msfixupdistributorsecurity sp_msfixupftpinfo sp_msfixupsharedagentproperties sp_msfixupuseftp sp_msfixupworkingdirectory sp_msflush_access_cache sp_msflush_command sp_msforeach_worker sp_msforeachdb sp_msforeachtable sp_msgen_sync_tran_procs sp_msgenreplnickname sp_msgentablenickname sp_msget_agent_names sp_msget_attach_state sp_msget_col_position sp_msget_colinfo sp_msget_current_activity sp_msget_file_existence sp_msget_jobstate sp_msget_load_hint sp_msget_map_position sp_msget_mergepullsubsagent_owner sp_msget_oledbinfo sp_msget_publication_from_taskname sp_msget_publisher_rpc sp_msget_pullsubsagent_owner sp_msget_qualified_name sp_msget_setup_paths sp_msget_shared_agent sp_msget_subtypedatasrc sp_msget_synctran_column sp_msget_synctran_commands sp_msget_type sp_msgetalertinfo sp_msgetarticlereinitvalue sp_msgetbeforetableinsert sp_msgetcolordinalfromcolname sp_msgetcolumnlist sp_msgetconflictinsertproc sp_msgetconflicttablename sp_msgetchangecount sp_msgetlastrecgen sp_msgetlastsentgen sp_msgetlastsentrecgens sp_msgetlastupdatedtime sp_msgetmakegenerationapplock sp_msgetmergelastupdatedtime sp_msgetmetadatabatch sp_msgetonerow sp_msgetpubinfo sp_msgetreplicainfo sp_msgetreplnick sp_msgetrowmetadata sp_msgetserverproperties sp_msgetsubscriberinfo sp_msgettablecontents sp_msgettools_path sp_msgettrancftsrcrow sp_msgettranconflictname sp_msgettranconflictrow sp_msgettranlastupdatedtime sp_msgettypestringudt sp_msgetversion sp_msgetviewcolumnlist sp_msguidtostr sp_mshasdbaccess sp_mshelp_distdb sp_mshelp_identity_property sp_mshelp_replication_status sp_mshelp_replication_table sp_mshelpalterbeforetable sp_mshelpcolumns sp_mshelpconflictpublications sp_mshelpcreatebeforetable sp_mshelpdestowner sp_mshelpfulltextindex sp_mshelpfulltextscript sp_mshelpindex sp_mshelpmergearticles sp_mshelpmergeconflictcounts sp_mshelpmergeconflictpublications sp_mshelpmergedynamicsnapshotjob sp_mshelpmergeidentity sp_mshelpmergeschemaarticles sp_mshelpobjectpublications sp_mshelptranconflictcounts sp_mshelptranconflictpublications sp_mshelptype sp_mshelpvalidationdate sp_mschange_priority sp_mschange_retention sp_mschangearticleresolver sp_mschangemergeschemaarticle sp_mschangeobjectowner sp_mschangeschemaarticle sp_mscheck_agent_instance sp_mscheck_subscription sp_mscheck_uid_owns_anything sp_mscheckatpublisher sp_mscheckexistsgeneration sp_mscheckidentityrange sp_mscheckmergereplication sp_mscheckmetadatamatch sp_mschecksnapshotstatus sp_mscheckvalidsystables sp_mschunkgeneration sp_msifexistsremotelogin sp_msindexcolfrombin sp_msindexspace sp_msinit_replication_perfmon sp_msinit_subscription_agent sp_msinitdynamicsubscriber sp_msinsertbeforeimageclause sp_msinsertcontents sp_msinsertdeleteconflict sp_msinserterrorlineage sp_msinsertgenerationschemachanges sp_msinsertgenhistory sp_msinsertschemachange sp_msinstance_qv sp_msis_col_replicated sp_msis_identity_insert sp_msis_pk_col sp_msisnonpkukupdateinconflict sp_msispkupdateinconflict sp_msispulldistributionjobnamegenerated sp_msispullmergejobnamegenerated sp_mskilldb sp_msload_replication_status sp_mslocalizeinterruptedgenerations sp_mslocktable sp_msloginmappings sp_msmakearticleprocs sp_msmakeconflictinsertproc sp_msmakeconflicttable sp_msmakectsview sp_msmakedynsnapshotvws sp_msmakeexpandproc sp_msmakegeneration sp_msmakeinsertproc sp_msmakejoinfilter sp_msmakeselectproc sp_msmakesystableviews sp_msmaketempinsertproc sp_msmaketrancftproc sp_msmakeupdateproc sp_msmakeviewproc sp_msmaptype sp_msmark_proc_norepl sp_msmarkreplinfo sp_msmarkschemaobject sp_msmatchkey sp_msmergepublishdb sp_msmergesubscribedb sp_msmergeupdatelastsyncinfo sp_msobjectprivs sp_msobjsearch sp_mspad_command sp_mspost_auto_proc sp_msprep_exclusive sp_msprepare_mergearticle sp_msprepare_sub_for_detach sp_mspreparecleanup sp_mspropagateschematorepubs sp_msproxiedmetadata sp_mspub_adjust_identity sp_mspublicationcleanup sp_mspublicationview sp_mspublishdb sp_mspurgecontentsorphans sp_msquerysubtype sp_msquiesceforcleanup sp_msquiescecheck sp_msquiescetriggersoff sp_msquiescetriggerson sp_msreenable_check sp_msrefcnt sp_msregistersubscription sp_msreinit_article sp_msreinit_failed_subscriptions sp_msreinit_hub sp_msreinitmergepublication sp_msreleasemakegenerationapplock sp_msreleaseslotlock sp_msremove_mergereplcommand sp_msremove_userscript sp_msremovedbreplication sp_msremoveoffloadparameter sp_msrepl_addrolemember sp_msrepl_backup_complete sp_msrepl_backup_start sp_msrepl_dbrole sp_msrepl_droprolemember sp_msrepl_fixpalrole sp_msrepl_gettype_mappings sp_msrepl_check_server sp_msrepl_isdbowner sp_msrepl_linkedservers_rowset sp_msrepl_pal_rolecheck sp_msrepl_schema sp_msrepl_startup sp_msrepl_validate_dts_package sp_msreplcheck_connection sp_msreplcheck_name sp_msreplcheck_permission sp_msreplcheck_publish sp_msreplcheck_pull sp_msreplcheck_qv sp_msreplcheck_subscribe sp_msreplcheckoffloadserver sp_msreplicationcompatlevel sp_msreplraiserror sp_msreplrole sp_msreplsup_table_has_pk sp_msreplupdateschema sp_msreseed sp_msreset_attach_state sp_msreset_queue sp_msreset_queued_reinit sp_msreset_synctran_bit sp_msrestore_sub sp_msrestore_sub_merge sp_msrestore_sub_tran sp_msretrieve_mergepublication sp_msretrieve_publication sp_msretrieve_publication_attributes sp_msscript_article_view sp_msscript_beginproc sp_msscript_begintrig1 sp_msscript_begintrig2 sp_msscript_compensating_insert sp_msscript_compensating_send sp_msscript_delete_pubwins sp_msscript_delete_statement sp_msscript_delete_subwins sp_msscript_dri sp_msscript_endproc sp_msscript_endtrig sp_msscript_executionmode_stmt sp_msscript_insert_pubwins sp_msscript_insert_statement sp_msscript_insert_subwins sp_msscript_missing_row_check sp_msscript_multirow_trigger sp_msscript_params sp_msscript_pkvar_assignment sp_msscript_procbodystart sp_msscript_pub_upd_trig sp_msscript_security sp_msscript_singlerow_trigger sp_msscript_sync_del_proc sp_msscript_sync_del_trig sp_msscript_sync_ins_proc sp_msscript_sync_ins_trig sp_msscript_sync_upd_proc sp_msscript_sync_upd_trig sp_msscript_trigger_assignment sp_msscript_trigger_exec_rpc sp_msscript_trigger_fetch_statement sp_msscript_trigger_update_checks sp_msscript_trigger_updates sp_msscript_trigger_variables sp_msscript_trigger_version_updates sp_msscript_update_pubwins sp_msscript_update_statement sp_msscript_update_subwins sp_msscript_validate_subscription sp_msscript_where_clause sp_msscriptdatabase sp_msscriptdb_worker sp_msscriptdelconflictfinder sp_msscriptinsertconflictfinder sp_msscriptmvastable sp_msscriptmvastableidx sp_msscriptmvastablenci sp_msscriptmvastablepkc sp_msscriptupdateconflictfinder sp_msscriptviewproc sp_mssendtosqlqueue sp_msset_current_activity sp_msset_sub_guid sp_msset_subscription_properties sp_mssetaccesslist sp_mssetalertinfo sp_mssetartprocs sp_mssetbit sp_mssetconflictscript sp_mssetconflicttable sp_mssetcontext_replagent sp_mssetfilteredstatus sp_mssetfilterparent sp_mssethighestversion sp_mssetlastrecgen sp_mssetlastsentgen sp_mssetreplicainfo sp_mssetreplicastatus sp_mssetrowmetadata sp_mssetserverproperties sp_mssetsubscriberinfo sp_mssettopology sp_mssetupbelongs sp_mssetupbelongs_withoutviewproc sp_mssetupnotbelongs sp_mssetupworktables sp_mssharedfixeddisk sp_mssqldmo70_version sp_mssqldmo80_version sp_mssqlole_version sp_mssqlole65_version sp_mssub_cleanup_orphans sp_mssub_cleanup_prop_table sp_mssub_check_identity sp_mssub_set_identity sp_mssubscription_enabled_for_syncmgr sp_mssubscriptionvalidated sp_mssubsetpublication sp_mssubst_filter_name sp_mssubst_filter_names sp_mstable_has_unique_index sp_mstable_not_modifiable sp_mstablechecks sp_mstablekeys sp_mstablenamefromnick sp_mstablenickname sp_mstablerefs sp_mstablespace sp_mstestbit sp_msunc_to_drive sp_msuniquecolname sp_msuniquename sp_msuniqueobjectname sp_msuniquetempname sp_msunmarkifneeded sp_msunmarkreplinfo sp_msunmarkschemaobject sp_msunregistersubscription sp_msupdate_agenttype_default sp_msupdate_mqserver_distdb sp_msupdate_mqserver_subdb sp_msupdate_replication_status sp_msupdatecontents sp_msupdategenhistory sp_msupdatelastsyncinfo sp_msupdatesharedagentproperties sp_msupdateschemachange sp_msupdatesysmergearticles sp_msupg_createcatalogcomputedcols sp_msupg_dosystabcatalogupgrades sp_msupg_dropcatalogcomputedcols sp_msupg_recreatecatalogfaketables sp_msupg_recreatesystemviews sp_msupg_removesystemcomputedcolumns sp_msupg_upgradecatalog sp_msupgradeconflicttable sp_msuplineageversion sp_msvalidate_agent_parameter sp_msvalidate_subscription sp_msvalidatearticle sp_msverifytranfilter sp_oacreate sp_oadestroy sp_oageterrorinfo sp_oagetproperty sp_oamethod sp_oasetproperty sp_oastop sp_objectfilegroup sp_oledb_column_constraints sp_oledb_database sp_oledb_defdb sp_oledb_deflang sp_oledb_indexinfo sp_oledb_language sp_oledb_ro_usrname sp_oledbinfo sp_password sp_pkeys sp_populateqtraninfo sp_prepare sp_prepexec sp_prepexecrpc sp_primary_keys_rowset sp_primarykeys sp_procedure_params_rowset sp_procedures_rowset sp_processmail sp_procoption sp_prop_oledb_provider sp_provider_types_rowset sp_publication_validation sp_publishdb sp_readerrorlog sp_readwebtask sp_recompile sp_refreshsubscriptions sp_refreshview sp_reinitmergepullsubscription sp_reinitmergesubscription sp_reinitpullsubscription sp_reinitsubscription sp_releaseapplock sp_releaseschemalock sp_remoteoption sp_remove_tempdb_file sp_removedbreplication sp_removesrvreplication sp_rename sp_renamedb sp_repladdcolumn sp_replcmds sp_replcounters sp_repldeletequeuedtran sp_repldone sp_repldropcolumn sp_replflush sp_replica sp_replication_agent_checkup sp_replicationdboption sp_replicationoption sp_replincrementlsn sp_replincrementlsn_internal sp_replpostcmd sp_replpostschema sp_replpostsyncstatus sp_replpostsyncstatus_int sp_replproberemoteserver sp_replqueuemonitor sp_replrestart sp_replscriptuniquekeywhereclause sp_replsendtoqueue sp_replsetoriginator sp_replsetoriginator_internal sp_replsetoriginator_pal sp_replsetsyncstatus sp_replshowcmds sp_replsqlqgetrows sp_replsync sp_repltablehasnonpkuniquekey sp_repltrans sp_replupdateschema sp_replwritetovarbin sp_reset_connection sp_resetstatus sp_resolve_logins sp_restoredbreplication sp_resyncexecute sp_resyncexecutesql sp_resyncmergesubscription sp_resyncprepare sp_resyncuniquetable sp_revoke_publication_access sp_revokedbaccess sp_revokelogin sp_runwebtask sp_script_insertforcftresolution sp_script_reconciliation_delproc sp_script_reconciliation_insproc sp_script_reconciliation_xdelproc sp_script_synctran_commands sp_scriptdelproc sp_scriptdynamicupdproc sp_scriptinsproc sp_scriptmappedupdproc sp_scriptpkwhereclause sp_scriptpublicationcustomprocs sp_scriptpubwinsrefreshcursorvars sp_scriptreconwhereclause sp_scriptsubconflicttable sp_scriptupdateparams sp_scriptupdproc sp_scriptxdelproc sp_scriptxupdproc sp_sdidebug sp_server_info sp_serveroption sp_setapprole sp_setnetname sp_setreplfailovermode sp_settriggerorder sp_setuserbylogin sp_showrowreplicainfo sp_schemata_rowset sp_spaceused sp_special_columns sp_sproc_columns sp_sqlexec sp_srvrolepermission sp_statistics sp_statistics_rowset sp_stored_procedures sp_subscribe sp_subscription_cleanup sp_table_constraints_rowset sp_table_privileges sp_table_privileges_ex sp_table_privileges_rowset sp_table_statistics_rowset sp_table_validation sp_tablecollations sp_tableoption sp_tables sp_tables_ex sp_tables_info_rowset sp_tables_rowset sp_tableswc sp_tempdbspace sp_trace_create sp_trace_generateevent sp_trace_getdata sp_trace_setevent sp_trace_setfilter sp_trace_setstatus sp_unbindefault sp_unbindrule sp_unprepare sp_unsubscribe sp_updateextendedproperty sp_updatestats sp_user_counter1 sp_user_counter10 sp_user_counter2 sp_user_counter3 sp_user_counter4 sp_user_counter5 sp_user_counter6 sp_user_counter7 sp_user_counter8 sp_user_counter9 sp_validatelogins sp_validatemergepublication sp_validatemergepullsubscription sp_validatemergesubscription sp_validatepropertyinputs sp_validlang sp_validname sp_verify_publication sp_vupgrade_distdb sp_vupgrade_mergetables sp_vupgrade_mssubscription_properties sp_vupgrade_publisher sp_vupgrade_publisherdb sp_vupgrade_registry sp_vupgrade_replication sp_vupgrade_replmsdb sp_vupgrade_subpass sp_vupgrade_subscription_databases sp_vupgrade_subscription_tables sp_vupgrade_syscol_status sp_who sp_who2 sp_xml_preparedocument sp_xml_removedocument xp_adsirequest xp_availablemedia xp_cleanupwebtask xp_cmdshell xp_controlqueueservice xp_convertwebtask xp_createprivatequeue xp_decodequeuecmd xp_deletemail xp_deleteprivatequeue xp_dirtree xp_displayparamstmt xp_displayqueuemesgs xp_dropwebtask xp_dsninfo xp_enum_activescriptengines xp_enum_oledb_providers xp_enumcodepages xp_enumdsn xp_enumerrorlogs xp_enumgroups xp_eventlog xp_execresultset xp_fileexist xp_findnextmsg xp_fixeddrives xp_get_mapi_default_profile xp_get_mapi_profiles xp_get_tape_devices xp_getadmingroupname xp_getfiledetails xp_getnetname xp_getprotocoldllinfo xp_grantlogin xp_instance_regaddmultistring xp_instance_regdeletekey xp_instance_regdeletevalue xp_instance_regenumkeys xp_instance_regenumvalues xp_instance_regread xp_instance_regremovemultistring xp_instance_regwrite xp_isntadmin xp_logevent xp_loginconfig xp_logininfo xp_makecab xp_makewebtask xp_mapdown_bitmap xp_mergelineages xp_mergexpusage xp_msadenabled xp_msadsiobjreg xp_msadsiobjregdb xp_msadsireg xp_msfulltext xp_mslocalsystem xp_msnt2000 xp_msplatform xp_msver xp_msx_enlist xp_ntsec_enumdomains xp_oledbinfo xp_orbitmap xp_peekqueue xp_printstatements xp_prop_oledb_provider xp_proxiedmetadata xp_qv xp_readerrorlog xp_readmail xp_readpkfromqueue xp_readpkfromvarbin xp_readwebtask xp_regaddmultistring xp_regdeletekey xp_regdeletevalue xp_regenumkeys xp_regenumvalues xp_regread xp_regremovemultistring xp_regwrite xp_repl_convert_encrypt xp_repl_encrypt xp_repl_help_connect xp_replproberemsrv xp_resetqueue xp_revokelogin xp_runwebtask xp_sendmail xp_servicecontrol xp_setsqlsecurity xp_showcolv xp_showlineage xp_sprintf xp_sqlagent_enum_jobs xp_sqlagent_is_starting xp_sqlagent_monitor xp_sqlagent_msx_account xp_sqlagent_notify xp_sqlagent_param xp_sqlagent_proxy_account xp_sqlmaint xp_sscanf xp_startmail xp_stopmail xp_subdirs xp_test_mapi_profile xp_unc_to_drive xp_unpackcab xp_updateftssqlaccount xp_userlock xp_varbintohexstr")

REBOL_KW = ("about abs absolute add alert alias all alter and any any-block? any-function? any-string? any-type? any-word? append arccosine arcsine arctangent array as-pair ask at attempt back binary? bind bitset? block? break brightness? browse build-tag caret-to-offset catch center-face change change-dir char? charset checksum choose clean-path clear clear-fields close comment complement component? compose compress confirm connected? construct context copy cosine datatype? date? debase decimal? decode-cgi decompress dehex delete detab difference dir? dirize disarm dispatch divide do do-events does dump-face dump-obj echo either else email? empty? enbase entab equal? error? even? event? exclude exists? exit exp extract fifth file? find first flash focus for forall foreach forever form forskip found? fourth free func function function? get get-modes get-word? greater-or-equal? greater? halt has hash? head head? help hide hide-popup if image? import-email in in-window? index? info? inform input input? insert integer? intersect issue? join last launch layout length? lesser-or-equal? lesser? library? license link? list-dir list? lit-path? lit-word? load load-image log-10 log-2 log-e logic? loop lowercase make make-dir make-face max maximum maximum-of min minimum minimum-of modified? mold money? multiply native? negate negative? next none? not not-equal? now number? object? odd? offset-to-caret offset? op? open or pair? paren? parse parse-xml path? pick poke port? positive? power prin print probe protect protect-system query quit random read read-io recycle reduce refinement? reform rejoin remainder remold remove remove-each rename repeat repend replace request request-color request-date request-download request-file request-list request-pass request-text resend return reverse routine? same? save script? second secure select send series? set set-modes set-net set-path? set-word? show show-popup sign? sine size-text size? skip sort source span? split-path square-root strict-equal? strict-not-equal? string? struct? stylize subtract suffix? switch tag? tail tail? tangent third throw time? to to-binary to-bitset to-block to-char to-date to-decimal to-email to-file to-get-word to-hash to-hex to-idate to-image to-integer to-issue to-list to-lit-path to-lit-word to-local-file to-logic to-money to-pair to-paren to-path to-rebol-file to-refinement to-set-path to-set-word to-string to-tag to-time to-tuple to-url to-word trace trim try tuple? type? unfocus union unique unprotect unset unset? until unview update upgrade uppercase url? usage use value? view viewed? wait what what-dir while within? word? write write-io xor zero?")

REBOL_KW2 = ("action? any-block? any-function? any-string? any-type? any-word? binary? bitset? block? char? component? connected? datatype? date? decimal? dir? email? empty? equal? error? even? event? exists? file? found? function? get-word? greater-or-equal greater? hash? head? image? index? info? input? integer? issue? length? lesser-or-equal? lesser? library? link-app? link? list? lit-path? lit-word? logic? modified? money? native? negative? none? not-equal? number? object? odd? offset? op? pair? paren? path? port? positive? rebol-command? rebol-encap? rebol-link? rebol-pro? rebol-view? refinement? routine? same? script? series? set-path? set-word? sign? size? strict-equal? strict-not-equal string? struct? suffix? tag? tail? time? tuple? type? unset? url? value? view? word? zero?")

REBOL_KW3 = ("action! any-block! any-function! any-string! any-type! any-word! binary! bitset! block! char! datatype! date! decimal! email! error! event! file! function! get-word! hash! image! integer! issue! library! list! lit-path! lit-word! logic! money! native! none! number! object! op! pair! paren! path! port! refinement! routine! series! set-path! set-word! string! struct! symbol! tag! time! tuple! unset! url! word!")

# MSSQL / REBOL host keywords (bundled N++ langs.model.xml "mssql"/"rebol" languages).
# The MSSQL operators list is not in langs.model.xml; it follows the
# Lexilla mssql test example SciTE.properties.
MSSQL_KW_OPERATORS = ("intersect except union")
# Scriptol keywords (the language has no Notepad++ entry; crafted from the
# Scriptol reference documentation).
SCRIPTOL_KW = ("alias and array bool break by case catch class const continue def default dict do dyn else end enum eq false file final float for foreach function goto if import in include int is isnt list load lock main method mod module new nil not null or print return script sleep string sum super switch text this throw to true try until use var when while with zero")
NCRON_KW = ("</JScript> </SCRIPT> </VBScript> <JScript> <VBScript> ACCESS-DATE BEEP CALL_DIAL CALL_HANGUP CHAR CLIPBOARD CONSOLE CREATION-DATE CUR-DATE DATE- DATE-INTERVAL DELAY DIAL DIR-CREATE DIR-DELETE DIR-EMPTY DIR-SIZE Day@ Domain ERR-MSG EXIST FILE-ACCESS-DATE FILE-APPEND FILE-COPY FILE-CREATE FILE-CREATION-DATE FILE-CROP FILE-DATE FILE-DELETE FILE-EMPTY FILE-EXIST FILE-MOVE FILE-RENAME FILE-SIZE FILE-WRITE FILE-WRITE-DATE FOR-CHILD-WINDOWS FOR-FILES FOR-WINDOWS FREE-SPACE GET-CUR-TIME GET-REG GET-VER GetTickCount HANGUP HIDE-ICON HINT HINT-OFF HINT-POS HINT-SIZE HINTW HOST-EXIST Hour@ IDLE INTERVAL IS-ARCHIVE IS-DIR IS-HIDDEN IS-READONLY IS-SYSTEM KILL LAUNCH LOG LOGGEDON LOGOFF LogonBatch LogonInteractive LogonNetwork MOUSE-LBCLK MOUSE-LBDCLK MOUSE-LBDN MOUSE-LBUP MOUSE-MOVE MOUSE-MOVER MOUSE-MOVEW MOUSE-RBCLK MOUSE-RBDCLK MOUSE-RBDN MOUSE-RBUP MSG Min@ Mon@ MonitorResponseTime NHOST-EXIST No ""ONLINE PAUSE PLAY-SOUND PLAY-SOUNDW POP3-CHECK POWEROFF PROC-EXIST PROC-TIME PURGE-OLD PURGE-OLDA PURGE-OLDW Password QSTART-APP QSTART-APPW QUERY QUIT RASDomain RASError RASPassword RASPhone RASSecPassword RASUser RE-ALL RE-MATCH REBOOT REG-DELETE-KEY REG-DELETE-VALUE REG-DWORD REG-SZ REMINDER RUN SEND-KEYS SEND-KEYS-DELAY SHOW-ICON SHUTDOWN START-APP START-APPW START-QUIT START-TIME Sec@ SecPassword THINT THINTW TimeSec@ TMSG TQUERY User WDay@ WIN-ACTIVATE WIN-ACTIVE WIN-CLICK WIN-CLOSE WIN-EXIST WIN-HIDE WIN-HWND WIN-MAXIMIZE WIN-MINIMIZE WIN-MOVE WIN-MOVER WIN-RESTORE WIN-SEND-KEYS WIN-SHOW WIN-TERMINATE WIN-TOPMOST WIN-VER WIN-WAIT WINAPI WRITE-DATE WatchClipboard WatchConnect WatchDir WatchDisconnect WatchDriveInsert WatchDriveRemove WatchFile WatchProc WatchProcStop WatchWinActivate WatchWinCreate WatchWinDestroy WatchWindow WinNT Year@ Yes")
NCRON_MOD = ("ALL AboveNormalPriority AsService BelowNormalPriority FILESONLY HighPriority IdlePriority LoadProfile NoActive NoDel NoLog NoRunAs NormalPriority OnceADay OnceAHour OnceAMonth OnceAWeek RECURSIVE RealtimePriority RunOnce SWHide ShowMaximized ShowMinimized ShowNoActivate ShowNormal StartIn StartPos StartSize TODEPTH WATCH-CHANGE-ATTRIBUTES WATCH-CHANGE-DIR-NAME WATCH-CHANGE-FILE-NAME WATCH-CHANGE-LAST-WRITE WATCH-CHANGE-SECURITY WATCH-CHANGE-SIZE WaitFor WatchSubtree WithoutProfile")


# OCaml host keywords (bundled Notepad++ langs.model.xml "caml" language).
CAML_KW = ("and as assert asr begin class constraint do done downto else end exception external false for fun function functor if in include inherit initializer land lazy let lor lsl lsr lxor match method mod module mutable new object of open or private rec sig struct then to true try type val virtual when while with")
CAML_KW2 = ("option Some None ignore ref lnot succ pred")
CAML_KW3 = ("array bool char float int list string unit")

# POV-Ray 3.7 scene language keywords (no host config in Notepad++'s
# langs.model.xml; taken from the language reference the lexer encodes).
POV_KW1 = ("declare local macro end if else elseif while switch case range break version include "
           "fopen fclose read write default ifdef ifndef undef render statistics warning error "
           "debug ifopen")
POV_KW2 = ("sphere box cylinder cone torus plane union intersection difference merge object camera "
           "light_source background texture pigment normal finish interior material light_group "
           "clipped_by bounded_by blob lathe prism sphere_sweep sor text isosurface parametric "
           "julia_fractal polygon triangle mesh mesh2 height_field rainbow sky_sphere fog "
           "global_settings composite")
POV_KW3 = ("rgb rgbf rgbt rgbft color vector transform rotate scale translate matrix location "
           "look_at direction up right angle sky perspective orthographic fisheye panoramic "
           "diffuse ambient specular roughness reflection refraction brilliance phong phong_size "
           "agate bozo checker granite marble wood gradient spiral1 spiral2 wrinkled bumps dents "
           "ripples waves turbulence octaves lambda omega")
POV_KW4 = ("x y z t u v pi Red Green Blue Cyan Magenta Yellow White Black Orange Blue Red Gray "
           "Clear yes no on off true false clock clock_delta clock_on final_frame final_clock "
           "image_width image_height frame_number version")
POV_KW5 = ("sin cos tan asin acos atan atan2 sqrt abs ceil floor min max pow exp log ln radians "
           "degrees mod div vlength vnormalize vdot vcross vrotate select concat str strlen "
           "substr asc chr val")



# Basic-family host keywords (bundled Notepad++ langs.model.xml).
BLITZ_KW = ("abs accepttcpstream acos after and apptitle asc asin atan atan2 automidhandle autosuspend availvidmem backbuffer banksize before bin calldll case ceil changedir channelpan channelpitch channelplaying channelvolume chr closedir closefile closemovie closetcpserver closetcpstream closeudpstream cls clscolor color colorblue colorgreen colorred commandline const copybank copyfile copyimage copypixel copypixelfast copyrect copystream cos countgfxdrivers countgfxmodes counthostips createbank createdir createimage createnetplayer createprocess createtcpserver createtimer createudpstream currentdate currentdir currenttime data debuglog default delay delete deletedir deletefile deletenetplayer desktopbuffer dim dottedip drawblock drawblockrect drawimage drawimagerect drawmovie each else else if elseif end end function end if end select " "end type endgraphics endif eof execfile exit exp false field filepos filesize filetype first flip float floor flushjoy flushkeys flushmouse fontheight fontname fontsize fontstyle fontwidth for forever freebank freefont freeimage freesound freetimer frontbuffer function gammablue gammagreen gammared getcolor getenv getkey getmouse gfxdrivername gfxmodedepth gfxmodeexists gfxmodeformat gfxmodeheight gfxmodewidth global gosub goto grabimage graphics graphicsbuffer graphicsdepth graphicsformat graphicsheight graphicswidth handleimage hex hidepointer hostip hostnetgame if imagebuffer imageheight imagerectcollide imagerectoverlap imagescollide imagesoverlap imagewidth imagexhandle imageyhandle include input insert instr int joinnetgame joydown joyhat joyhit joypitch joyroll joytype joyu joyudir joyv joyvdir joyx joyxdir " "joyy joyyaw joyydir joyz joyzdir keydown keyhit keywait last left len line loadanimimage loadbuffer loadfont loadimage loadsound local lockbuffer lockedformat lockedpitch lockedpixels log log10 loopsound lower lset maskimage mid midhandle millisecs mod morefiles mousedown mousehit mousex mousexspeed mousey mouseyspeed mousez mousezspeed movemouse movieheight movieplaying moviewidth netmsgdata netmsgfrom netmsgto netmsgtype netplayerlocal netplayername new next nextfile not null openfile openmovie opentcpstream or origin oval pausechannel pausetimer peekbyte peekfloat peekint peekshort pi playcdtrack playmusic playsound plot pokebyte pokefloat pokeint pokeshort print queryobject rand read readavail readbyte readbytes readdir readfile readfloat readint readline readpixel " "readpixelfast readshort readstring rect rectsoverlap recvnetmsg recvudpmsg repeat replace resettimer resizebank resizeimage restore resumechannel resumetimer return right rnd rndseed rotateimage rset runtimeerror sar savebuffer saveimage scaleimage scanline seedrnd seekfile select sendnetmsg sendudpmsg setbuffer setenv setfont setgamma setgfxdriver sgn shl showpointer shr sin soundpan soundpitch soundvolume sqr startnetgame step stop stopchannel stopnetgame str string stringheight stringwidth systemproperty tan tcpstreamip tcpstreamport tcptimeouts text tformfilter tformimage then tileblock tileimage timerticks to totalvidmem trim true type udpmsgip udpmsgport udpstreamip udpstreamport udptimeouts unlockbuffer until updategamma upper viewport vwait waitkey waitmouse waittimer wend while write writebyte ""writebytes writefile writefloat writeint writeline writepixel writepixelfast writeshort writestring xor")
PURE_KW = ("and break case continue data datasection declare declarecdll declaredll default deftype dim else elseif end enddatasection endenumeration endif endinterface endprocedure endselect endstructure endstructureunion enumeration extends fakereturn for foreach forever global gosub goto if includebinary includefile includepath interface newlist next or procedure procedurecdll proceduredll procedurereturn protected read repeat restore return select shared static step structure structureunion to until wend while xincludefile")
PURE_PP = ("compilercase compilerdefault compilerelse compilerendif compilerendselect compilerif compilerselect")
FREE_KW = ("append as asc asin asm atan2 atn beep bin binary bit bitreset bitset bload bsave byref byte byval call callocate case cbyte cdbl cdecl chain chdir chr cint circle clear clng clngint close cls color command common cons const continue cos cshort csign csng csrlin cubyte cuint culngint cunsg curdir cushort custom cvd cvi cvl cvlongint cvs cvshort data date deallocate declare defbyte defdbl defined defint deflng deflngint defshort defsng defstr defubyte defuint defulngint defushort dim dir do double draw dylibload dylibsymbol else elseif end enum environ environ$ eof eqv " "erase err error exec exepath exit exp export extern field fix flip for fre freefile function get getjoystick getkey getmouse gosub goto hex hibyte hiword if iif imagecreate imagedestroy imp inkey inp input instr int integer is kill lbound lcase left len let lib line lobyte loc local locate lock lof log long longint loop loword lset ltrim mid mkd mkdir mki mkl mklongint mks mkshort mod multikey mutexcreate mutexdestroy mutexlock mutexunlock name next not oct on once open option or out output overload paint palette pascal pcopy peek peeki " "peeks pipe pmap point pointer poke pokei pokes pos preserve preset print private procptr pset ptr public put random randomize read reallocate redim rem reset restore resume resume next return rgb rgba right rmdir rnd rset rtrim run sadd screen screencopy screeninfo screenlock screenptr screenres screenset screensync screenunlock seek statement seek function selectcase setdate setenviron setmouse settime sgn shared shell shl short shr sin single sizeof sleep space spc sqr static stdcall step stop str string string strptr sub swap system tab tan then threadcreate threadwait time time timer to ""trans trim type ubound ubyte ucase uinteger ulongint union unlock unsigned until ushort using va_arg va_first va_next val val64 valint varptr view viewprint wait wend while width window windowtitle with write xor zstring")
FREE_PP = ("#define #dynamic #else #endif #error #if #ifdef #ifndef #inclib #include #print #static #undef")

# Apache config keywords (bundled Notepad++ langs.model.xml "apache" language
# served by the conf lexer).
CONF_DIRECTIVES = ("serverroot listen loadmodule user group serveradmin servername"
                  "documentroot directoryoptions directorymatch ifmodule ifdefine"
                  "virtualhost errorlog loglevel customlog")
CONF_PARAMS = ("options indexOptions order allow deny from require accessfilename"
               "authname authtype authuserfile errordocument addtype addhandler")


# Lout keywords (from the Lout reference manual's predefined symbols).
LOUT_KW1 = "@FilterFrom @FilterTo @FilterInto @InitialFont @InitialBreak @InitialLanguage @PageHeaders @ListIntervals"
LOUT_KW2 = "&& ^^ || == => <= >= -> << >> <<>> ||| ..."
LOUT_KW3 = "def lang @Use @SetUpDoc IncludeInsert"


# SAS host keywords (bundled Notepad++ langs.model.xml "sas" language).
SAS_KW1 = ("abs addrlong airy allcomb allcombi allperm anyalnum anyalpha anycntrl anydigit anyfirst anygraph anylower anyname anyprint anypunct anyspace anyupper anyxdigit arcos arcosh arsin arsinh artanh atan atan2 attrc attrn band beta betainv bhamming_32 bhamming_hex blackclprc blackptprc blkshclprc blkshptprc blshift bnot bor brshift bxor byte call cat catq cats catt catx cdf ceil ceilz cexist char choosec choosen cinv clibexist close cmiss cnonct coalesce coalescec collate comb compare compbl compcost compfuzz compfuzz_miss compged complev compound compress compsrv_oval compsrv_unquote2 constant convx convxp cos cosh cot count countc countw csc css cumipmt cumprinc curobs " "cv daccdb daccdbsl daccsl daccsyd dacctab dairy datdif date datejul datepart datetime day dclose dcreate depdb depdbsl depsl depsyd deptab dequote deviance dhms dif digamma dim dinfo divide dlgcdir dnum dopen doptname doptnum dosubl dread dropnote dsname dur durp effrate envlen erf erfc euclid execute exist exp expm1 fact fappend fclose fcol fcopy fdelete fetch fetchobs fexist fget fileexist filename fileref finance find findc findw finfo finv fipname fipnamel fipstate first floor floorz fmtinfo fnonct fnote fopen foptname foptnum fpoint fpos fput fread frewind frlen fsep fuzz fwrite gaminv gamma " "garkhclprc garkhptprc gcd geodist geomean geomeanz getcasurl getlcaslib getlsessref getltag getoption getsessopt getvarc getvarn gitfn_clone gitfn_commit gitfn_commitfree gitfn_commit_get gitfn_commit_log gitfn_co_branch gitfn_del_branch gitfn_del_repo gitfn_diff gitfn_diff_free gitfn_diff_get gitfn_diff_idx_f gitfn_idx_add gitfn_idx_remove gitfn_mrg_branch gitfn_new_branch gitfn_pull gitfn_push gitfn_reset gitfn_reset_file gitfn_status gitfn_statusfree gitfn_status_get gitfn_version git_branch_chkout git_branch_delete git_branch_merge git_branch_new git_clone git_commit git_commit_free git_commit_get git_commit_log git_delete_repo git_diff git_diff_file_idx git_diff_free git_diff_get git_diff_to_file git_fetch git_index_add git_index_remove git_init_repo git_pull git_push git_rebase git_rebase_op git_ref_free git_ref_get git_ref_list git_reset git_reset_file git_set_url git_stash git_stash_apply git_stash_drop git_stash_pop git_status git_status_free git_status_get git_version graycode harmean harmeanz hashing hashing_file hashing_hmac hashing_hmac_file hashing_hmac_init hashing_init hashing_part hashing_term hash_fast_hex hash_xx_hex hbound hms " "holiday holidayck holidaycount holidayname holidaynx holidayny holidaytest hour htmldecode htmlencode ibessel ifc ifn index indexc indexw input inputc inputn int intcindex intck intcycle intfit intfmt intget intindex intnx intrr intseas intshift inttest intz iorcmsg ipmt iqr irr is8601_convert jbessel jsonpp juldate juldate7 kurtosis label lag largest lbound lcm lcomb left length lengthc lengthm lengthn lexcomb lexcombi lexperk lexperm lfact lgamma libname libref log log10 log1px log2 logbeta logcdf logistic logpdf logsdf lowcase lperm lpnorm mad margrclprc margrptprc max md5 mdy mean median min minute missing mod modexist module modulec modulen " "modz month mopen mort msplint mvalid n netpv nliteral nmiss nomrate normal notalnum notalpha notcntrl notdigit note notfirst notgraph notlower notname notprint notpunct notspace notupper notxdigit npv nvalid nwkdom open ordinal pathname pctl pdf peekclong peeklong perm pmt point poisson pokelong ppmt probbeta probbnml probbnrm probchi probf probgam probhypr probit probmc probmed probnegb probnorm probt propcase prxchange prxdebug prxfree prxmatch prxnext prxparen prxparse prxposn prxsubstr ptrlongadd put putc putn pvp qtr quantile quote ranbin rancau rancomb rand randperm ranexp rangam range rank rannor ranperk ranperm ranpoi rantbl rantri ranuni rename " "repeat resolve reverse rewind right rms round rounde roundz saving savings scan sdf sec second sessbusy sessfound set sha256 sha256hex sha256hmachex sign sin sinh skewness sleep smallest softmax sort sortc sortn soundex spedis sqrt squantile std stderr stdize stfips stname stnamel stream streaminit streamrewind strip subpad substr substrn sum sumabs symexist symget symglobl symlocal symput symputx sysexist sysget sysmsg sysparm sysprocessid sysprocessname sysprod sysrc system tan tanh time timepart timevalue tinv tnonct today translate transtrn tranwrd trigamma trim trimn trunc tslvl typeof tzoneid tzonename tzoneoff tzones2u tzoneu2s uniform upcase urldecode ""urlencode uss uuidgen var varfmt varinfmt varlabel varlen varname varnum varray varrayx vartype verify vformat vformatd vformatdx vformatn vformatnx vformatw vformatwx vformatx vinarray vinarrayx vinformat vinformatd vinformatdx vinformatn vinformatnx vinformatw vinformatwx vinformatx vlabel vlabelx vlength vlengthx vname vnamex vnext vtype vtypex vvalue vvaluex week weekday whichc whichn year yieldp yrdif yyq zipcity zipcitydistance zipfips zipname zipnamel zipstate")
SAS_KW2 = ("%abort %by %copy %display %do %do %else %end %global %goto %if %if %input %let %local %macro %mend %put %return %symdel %syscall %sysexec %syslput %sysmacdelete %sysmstoreclear %sysrput %then %to %until %while %window")
SAS_KW3 = ("%bquote %eval %index %kcmpres %kindex %kleft %klength %kscan %ksubstr %kupcase %length %nrbquote %nrquote %nrstr %qkleft %qkscan %qksubstr %qkupcase %qscan %qsubstr %qsysfunc %quote %qupcase %scan %str %substr %superq %symexist %symglobl %symlocal %sysevalf %sysfunc %sysget %sysmacexec %sysmacexist %sysmexecdepth %sysmexecname %sysprod %unquote %upcase")
SAS_KW4 = ("%include %list %run abort array attrib by call cards cards4 catname checkpoint comment continue data datalines datalines4 delete describe dm do drop else end endsas error execute execute_always file filename footnote format go if infile informat input keep label leave length libname link list lock lockdown lostcard merge missing modify null options output page put putlog redirect remove rename replace resetline retain return run sasfile select set skip stop sum sysecho systask then title to until update waitfor where while x")

# D host keywords (bundled Notepad++ langs.model.xml "d" language) and D-doc tags.
D_KW1 = ("abstract alias align asm assert auto body bool break byte case cast catch cdouble cent cfloat char class const continue creal dchar debug default delegate delete deprecated do double else enum export extern false final finally float for foreach foreach_reverse function goto idouble if ifloat immutable import in inout int interface invariant ireal is lazy long mixin module new nothrow null out override package pragma private protected public pure real ref return scope shared short static struct super switch synchronized template this throw true try typedef typeid typeof ubyte ucent ""uint ulong union unittest ushort version void volatile wchar while with")
D_DOC = "params returns examples throws"
D_TYPES = ("string wstring dstring size_t ptrdiff_t Object Exception")
D_KW5 = ("writeln writefln readf")
D_KW6 = ("sqrt cosh abs")
D_KW7 = ("File DirEntry Regex")

# Fortran host keywords (bundled Notepad++ langs.model.xml "fortran" language).
FORTRAN_KW1 = ("access action advance allocatable allocate apostrophe assign assignment associate "
               "asynchronous backspace bind blank blockdata call case character class close common "
               "complex contains continue critical cycle data deallocate decimal delim default "
               "dimension direct do dowhile double doubleprecision else elseif elsewhere encoding "
               "end endassociate endblockdata endcritical enddo endenum endfile endforall "
               "endfunction endif endinterface endmodule endprocedure endprogram endselect "
               "endsubmodule endsubroutine endtype endwhere entry enum eor equivalence err errmsg "
               "exist exit external file flush fmt forall form format formatted function go goto "
               "id if implicit in include inout integer inquire intent interface intrinsic iomsg "
               "iolength iostat kind len logical module name named namelist nextrec nml none "
               "nullify number only open opened operator optional out pad parameter pass pause "
               "pending pointer pos position precision print private procedure program protected "
               "public quote read readwrite real rec recl recursive result return rewind save "
               "select selectcase selecttype sequential sign size stat status stop stream "
               "submodule subroutine target then to type unformatted unit use value volatile "
               "wait where while write")
FORTRAN_KW2 = ("abs achar acos acosd adjustl adjustr aimag aimax0 aimin0 aint ajmax0 ajmin0 akmax0 "
               "akmin0 all allocated alog alog10 amax0 amax1 amin0 amin1 amod anint any asin "
               "asind associated atan atan2 atan2d atand bitest bitl bitlr bitrl bjtest bit_size "
               "bktest break btest cabs ccos cdabs cdcos cdexp cdlog cdsin cdsqrt ceiling cexp "
               "char clog cmplx conjg cos cosd cosh count cpu_time cshift csin csqrt dabs dacos "
               "dacosd dasin dasind datan datan2 datan2d datand date date_and_time dble dcmplx "
               "dconjg dcos dcosd dcosh dcotan ddim dexp dfloat dflotk dfloti dflotj digits dim "
               "dimag dint dlog dlog10 dmax1 dmin1 dmod dnint dot_product dprod dreal dsign dsin "
               "dsind dsinh dsqrt dtan dtand dtanh eoshift epsilon errsns exp exponent float "
               "floati floatj floatk floor fraction free huge iabs iachar iand ibclr ibits ibset "
               "ichar idate idim idint idnint ieor ifix iiabs iiand iibclr iibits iibset iidim "
               "iidint iidnnt iieor iifix iint iior iiqint iiqnnt iishft iishftc iisign ilen "
               "imax0 imax1 imin0 imin1 imod index inint inot int int1 int2 int4 int8 iqint "
               "iqnnt ior ishft ishftc isign isnan izext jiand jibclr jibits jibset jidim jidint "
               "jidnnt jieor jifix jint jior jiqint jiqnnt jishft jishftc jisign jmax0 jmax1 "
               "jmin0 jmin1 jmod jnint jnot jzext kiabs kiand kibclr kibits kibset kidim kidint "
               "kidnnt kieor kifix kind kint kior kishft kishftc kisign kmax0 kmax1 kmin0 kmin1 "
               "kmod knint knot kzext lbound leadz len len_trim lenlge lge lgt lle llt log log10 "
               "logical lshift malloc matmul max max0 max1 maxexponent maxloc maxval merge min "
               "min0 min1 minexponent minloc minval mod modulo mvbits nearest nint not "
               "nworkers number_of_processors pack popcnt poppar precision present product "
               "radix random random_number random_seed range real repeat reshape rrspacing "
               "rshift scale scan secnds selected_int_kind selected_real_kind set_exponent "
               "shape sign sin sind sinh size sizeof sngl snglq spacing spread sqrt sum "
               "system_clock tan tand tanh tiny transfer transpose trim ubound unpack verify")
FORTRAN_KW3 = ("cdabs cdcos cdexp cdlog cdsin cdsqrt cotan cotand dcmplx dconjg dcotan dcotand "
               "decode dimag dll_export dll_import doublecomplex dreal dvchk encode find flen "
               "flush getarg getcharqq getcl getdat getenv gettim hfix ibchng identifier imag "
               "int1 int2 int4 intc intrup invalop iostat_msg isha ishc ishl jfix lacfar locking "
               "locnear map nargs nbreak ndperr ndpexc offset ovefl peekcharqq precfill prompt "
               "qabs qacos qacosd qasin qasind qatan qatand qatan2 qcmplx qconjg qcos qcosd "
               "qcosh qdim qexp qext qextd qfloat qimag qlog qlog10 qmax1 qmin1 qmod qreal qsign "
               "qsin qsind qsinh qsqrt qtan qtand qtanh ran rand randu rewrite segment setdat "
               "settim system timer undfl unlock union val virtual volatile zabs zcos zexp zlog "
               "zsin zsqrt")

# Verilog host keywords (bundled Notepad++ langs.model.xml "verilog" language).
VLOG_KW1 = ("accept_on alias always always_comb always_ff always_latch and assert assign "
"assume attribute automatic before begin bind bins binsof bit break buf bufif0 bufif1 byte "
"case casex casez cell chandle checker class clocking cmos config const constraint context "
"continue cover covergroup coverpoint cross deassign default defparam design disable dist "
"do edge else end endattribute endcase endchecker endclass endclocking endconfig "
"endfunction endgenerate endgroup endinterface endmodule endpackage endprimitive "
"endprogram endproperty endsequence endspecify endtable endtask enum event eventually "
"expect export extends extern final first_match for force foreach forever fork forkjoin "
"function generate genvar global highz0 highz1 if iff ifnone ignore_bins illegal_bins "
"implements implies import incdir include initial inout input inside instance int integer "
"interconnect interface intersect join join_any join_none large let liblist library local "
"localparam logic longint macromodule matches medium modport module nand negedge nettype "
"new nexttime nmos nor noshowcancelled not notif0 notif1 null or output package packed "
"parameter pmos posedge primitive priority program property protected pull0 pull1 pulldown "
"pullup pulsestyle_ondetect pulsestyle_onevent pure rand randc randcase randsequence rcmos "
"real realtime ref reg reject_on release repeat restrict return rnmos rpmos rtran rtranif0 "
"rtranif1 scalared sequence shortint shortreal showcancelled signed small soft solve "
"specify specparam static string strong strong0 strong1 struct super supply0 supply1 "
"sync_accept_on sync_reject_on s_always s_eventually s_nexttime s_until s_until_with "
"table tagged task this throughout time timeprecision timeunit tran tranif0 tranif1 tri "
"tri0 tri1 triand trior trireg type typedef union unique unique0 unsigned until "
"until_with untyped use var vectored virtual void wait wait_order wand weak weak0 weak1 "
"while wildcard wire with within wor xnor xor")
VLOG_KW2 = ("$acos $clog2 $display $finish $fopen $fullskew $info $itor $monitor $onehot "
"$onehot0 $past $period $pow $random $readmemb $readmemh $realtobits $recovery $rewind "
"$rose $rtoi $sampled $setup $signed $sin $size $sqrt $stime $stop $strobe $time "
"$timeformat $typename $unsigned $urandom $urandom_range $value$plusargs $warning $write")
VLOG_KW5 = "doc_kw_one doc_kw_two DOCUPPER"
VLOG_DEFS = ("WIDTH=8 DATA_MEM 'DEPTH 4 addr(name) = name + 1 FLAG")

# COBOL host keywords (bundled Notepad++ langs.model.xml "cobol" language).
COBOL_A_KW = (
        "configuration data declaratives division environment file file-control function function-id "
        "i-o i-o-control identification input input-output linkage local-storage output procedure "
        "program program-id screen section special-names working-storage exec end-exec")
COBOL_B_KW = (
        "accept add allocate alter call cancel close commit compute continue delete destroy disable "
        "display divide enable entry evaluate also when exit free generate go to goback if else "
        "initialize initiate inquire invoke inspect merge modify move multiply next sentence open "
        "perform purge raise read ready receive release reset resume return rewrite rollback search "
        "send set sort start stop string subtract suppress terminate transform unlock unstring use "
        "validate write end-accept end-add end-call end-compute end-delete end-display end-divide "
        "end-evaluate end-if end-multiply end-of-page end-perform end-read end-receive end-return "
        "end-rewrite end-search end-start end-string end-subtract end-unstring end-write copy replace "
        "abs acos annuity asin atan boolean-of-integer byte-length char char-national "
        "combined-datetime concatenate cos currency-symbol current-date date-of-integer "
        "date-to-yyyymmdd day-of-integer day-to-yyyyddd display-of e exception-file exception-file-n "
        "exception-location exception-location-n exception-statement exception-status exp exp10 "
        "factorial formatted-current-date formatted-date formatted-datetime formatted-time "
        "fraction-part highest-algebraic integer integer-of-boolean integer-of-date integer-of-day "
        "integer-of-formatted-date integer-part length length-an locale-compare locale-date "
        "locale-time locale-time-from-seconds log log10 lower-case lowest-algebraic max mean median "
        "midrange min mod module-caller-id module-date module-formatted-date module-id module-path "
        "module-source module-time monetary-decimal-point monetary-thousands-separator national-of "
        "numeric-decimal-point numeric-thousands-separator numval numval-c numval-f ord ord-max "
        "ord-min pi present-value random range rem reverse seconds-from-formatted-time "
        "seconds-past-midnight sign sin sqrt standard-compare standard-deviation stored-char-length "
        "substitute substitute-case sum tan test-date-yyyymmdd test-day-yyyyddd "
        "test-formatted-datetime test-numval test-numval-c test-numval-f trim upper-case variance "
        "when-compiled year-to-yyyy")
COBOL_EXT_KW = (
        "high-value high-values low-value low-values space spaces quote quotes zero zeroes zeros "
        "author date-compiled date-modified date-written installation remarks security cob-crt-status "
        "debug-item debug-line debug-name debug-sub-1 debug-sub-2 debug-sub-3 debug-contents "
        "number-of-call-parameters return-code return-code-unsigned sort-return tally dialect-all "
        "jnienvptr json-code linage-counter shift-in shift-out sort-control sort-core-size "
        "sort-file-size sort-message sort-mode-size xml-code xml-event xml-information xml-namespace "
        "xml-namespace-prefix xml-nnamespace xml-nnamespace-prefix xml-ntext xml-text sysin sysipt "
        "stdin sysout syslist syslst stdout print printer printer-1 syserr stderr console c01 c02 c03 "
        "c04 c05 c06 c07 c08 c09 c10 c11 c12 csp formfeed call-convention switch-0 switch-1 switch-2 "
        "switch-3 switch-4 switch-5 switch-6 switch-7 switch-8 switch-9 switch-10 switch-11 switch-12 "
        "switch-13 switch-14 switch-15 switch-16 switch-17 switch-18 switch-19 switch-20 switch-21 "
        "switch-22 switch-23 switch-24 switch-25 switch-26 switch-27 switch-28 switch-29 switch-30 "
        "switch-31 switch-32 switch-33 switch-34 switch-35 switch-36 upsi-0 upsi-1 upsi-2 upsi-3 "
        "upsi-4 upsi-5 upsi-6 upsi-7 access active-class address advancing after aligned all alphabet "
        "alphabetic alphabetic-lower alphabetic-upper alphanumeric alphanumeric-edited alternate and "
        "any anycase are area areas as ascending assign at automatic b-and b-not b-or b-xor based "
        "before binary binary-char binary-double binary-long binary-sequential binary-short bit blank "
        "block boolean bottom by cd cf ch character characters class class-id clock-units code-set "
        "col collating cols column columns comma common communication comp comp-3 comp-5 "
        "computational computational-3 computational-5 condition constant contains content control "
        "controls converting corr corresponding count crt currency cursor data-pointer date day "
        "day-of-week de debugging decimal-point default delimited delimiter depending descending "
        "destination detail down duplicates dynamic ec egi emi end enter eo eop equal equals error "
        "esi every exception exception-object exclusive extend external factory false "
        "farthest-from-zero fd filler final first float-binary-128 float-binary-32 float-binary-64 "
        "float-decimal-16 float-decimal-34 float-extended float-infinity float-long "
        "float-not-a-number-quiet float-not-a-number-signaling float-short footing for format from "
        "function-pointer get giving global greater group group-usage heading in in-arithmetic-range "
        "index indexed indicate inherits initial initialized interface interface-id into invalid is "
        "just justified key label last leading left less limit limits linage line line-counter "
        "line-sequential lines locale lock manual message method method-id minus mode modules "
        "multiple national national-edited native nearest-to-zero negative negative-infinity nested "
        "no not null number numbers numeric numeric-edited object object-computer object-reference "
        "occurs of off omitted on only optional options or order organization other overflow override "
        "packed-decimal padding page page-counter pf ph physical pic picture plus pointer position "
        "positive positive-infinity present previous printing procedures proceed program-pointer "
        "property prototype queue raising rd record records redefines reel reference references "
        "relative remainder removal renames replacing report reporting reports repository rerun "
        "reserve retry returning reversed rewind rf rh right rounded run same sd segment "
        "segment-limit select self separate sequence sequential sharing signed size sort-merge source "
        "source-computer sources standard standard-1 standard-2 status step sub-queue-1 sub-queue-2 "
        "sub-queue-3 super symbolic sync synchronized system-default table tallying terminal test "
        "text than then through thru time times top trailing true type typedef unit universal "
        "unsigned until up upon usage user-default using val-status valid validate-status value "
        "values varying with words arithmetic attribute auto away-from-zero background-color bell "
        "binary-c-long binary-encoding blink capacity center chaining classification cobol comp-1 "
        "comp-4 comp-6 comp-x computational-1 computational-4 computational-6 computational-x cycle "
        "decimal-encoding entry-convention eol eos erase expands float-binary float-decimal "
        "float-not-a-number foreground-color forever full high-order-left high-order-right highlight "
        "ignoring implements intermediate intrinsic lc_all lc_collate lc_ctype lc_messages "
        "lc_monetary lc_numeric lc_time lowlight memory nearest-away-from-zero "
        "nearest-even-intermediate nearest-toward-zero none normal paragraph prefixed prohibited "
        "recursive relation required reverse-video rounding seconds secure short standard-binary "
        "standard-decimal statement strong structure symbol tape toward-greater toward-lesser "
        "truncation ucs-4 underline utf-16 utf-8 yyyyddd yyyymmdd 3-d apply background "
        "background-high background-low bar blob bold box busy cbl clob combo-box dbclob dbcs draw "
        "drop grid grip high hot-track hscroll hscroll-pos id imp kanji low num-rows o-fill "
        "oostackptr pos prompt public rowid scroll scroll-bar shadow skip1 skip2 skip3 sql tab "
        "track-thumb unbounded variant virtual-width vscroll vscroll-bar vscroll-pos wait width wrap "
        "xml")

# Erlang host keywords (bundled Notepad++ langs.model.xml "erlang" language).
ERL_KW = ("after and andalso band begin bnot bor bsl bsr bxor case catch cond div end fun if "
          "let not of or orelse query receive rem try when xor")
ERL_BIFS = ("abs apply atom_to_binary atom_to_list binary_to_atom byte_size check_process_code "
            "date delete_module demonitor disconnect_node element erase exit float "
            "float_to_list get_keys group_leader integer_to_list is_alive is_atom is_boolean "
            "length link list_to_atom list_to_pid list_to_tuple load_module localtime "
            "make_ref monitor node nodes now open_port pid_to_list ports preloaded put round "
            "self setelement size spawn spawn_link spawn_monitor split_binary stats "
            "term_to_binary time throw tl trunc tuple_to_list unlink unregister whereis")
ERL_PREPROC = "-define -else -endif -ifdef -ifndef -include -include_lib -undef"
ERL_MODATT = "-behavior -behaviour -compile -export -file -import -module -record -spec -type -vsn"
ERL_DOC = ("@author @clear @copyright @deprecated @doc @docfile @end @equiv @headerfile "
           "@hidden @private @reference @see @since @spec @throws @title @todo @type @version")
ERL_DOCMACRO = "@date @docRoot @link @module @package @section @time @type @version"

# NSIS host keywords (bundled Notepad++ langs.model.xml "nsis" language).
NSIS_INSTRE1 = (
        "Abort AddBrandingImage AddSize AllowRootDirInstall AllowSkipFiles AutoCloseWindow BGFont "
        "BGGradient BrandingText BringToFront Call CallInstDLL Caption ChangeUI CheckBitmap ClearErrors "
        "CompletedText ComponentText CopyFiles CPU CRCCheck CreateDirectory CreateFont CreateShortcut "
        "Delete DeleteINISec DeleteINIStr DeleteRegKey DeleteRegValue DetailPrint DetailsButtonText "
        "DirText DirVar DirVerify EnableWindow EnumRegKey EnumRegValue Exch Exec ExecShell "
        "ExecShellWait ExecWait ExpandEnvStrings File FileBufSize FileClose FileErrorText FileOpen "
        "FileRead FileReadByte FileReadUTF16LE FileReadWord FileSeek FileWrite FileWriteByte "
        "FileWriteUTF16LE FileWriteWord FindClose FindFirst FindNext FindWindow FlushINI Function "
        "FunctionEnd GetCurInstType GetCurrentAddress GetDlgItem GetDLLVersion GetDLLVersionLocal "
        "GetErrorLevel GetFileTime GetFileTimeLocal GetFullPathName GetFunctionAddress GetInstDirError "
        "GetKnownFolderPath GetLabelAddress GetRegView GetShellVarContext GetTempFileName GetWinVer "
        "Goto HideWindow Icon IfAbort IfAltRegView IfErrors IfFileExists IfRebootFlag IfRtlLanguage "
        "IfShellVarContextAll IfSilent InitPluginsDir InstallButtonText InstallColors InstallDir "
        "InstallDirRegKey InstProgressFlags InstType InstTypeGetText InstTypeSetText Int64Cmp Int64CmpU "
        "Int64Fmt IntCmp IntCmpU IntFmt IntOp IntPtrCmp IntPtrCmpU IntPtrOp IsWindow LangString "
        "LangStringUP LicenseBkColor LicenseData LicenseForceSelection LicenseLangString LicenseText "
        "LoadAndSetImage LoadLanguageFile LockWindow LogSet LogText ManifestAppendCustomString "
        "ManifestDisableWindowFiltering ManifestDPIAware ManifestDPIAwareness ManifestGdiScaling "
        "ManifestLongPathAware ManifestMaxVersionTested ManifestSupportedOS MessageBox MiscButtonText "
        "Name Nop OutFile Page PageCallbacks PageEx PageExEnd PEAddResource PEDllCharacteristics "
        "PERemoveResource PESubsysVer Pop Push Quit ReadEnvStr ReadINIStr ReadMemory ReadRegDWORD "
        "ReadRegStr Reboot RegDLL Rename RequestExecutionLevel ReserveFile Return RMDir SearchPath "
        "Section SectionEnd SectionGetFlags SectionGetInstTypes SectionGetSize SectionGetText "
        "SectionGroup SectionGroupEnd SectionIn SectionInstType SectionSetFlags SectionSetInstTypes "
        "SectionSetSize SectionSetText SendMessage SetAutoClose SetBrandingImage SetCompress "
        "SetCompressionLevel SetCompressor SetCompressorDictSize SetCtlColors SetCurInstType "
        "SetDatablockOptimize SetDateSave SetDetailsPrint SetDetailsView SetErrorLevel SetErrors "
        "SetFileAttributes SetFont SetOutPath SetOverwrite SetPluginUnload SetRebootFlag SetRegView "
        "SetShellVarContext SetSilent ShowInstDetails ShowUninstDetails ShowWindow SilentInstall "
        "SilentUnInstall Sleep SpaceTexts StrCmp StrCmpS StrCpy StrLen SubCaption SubSection "
        "SubSectionEnd Target Unicode UninstallButtonText UninstallCaption UninstallExeName "
        "UninstallIcon UninstallSubCaption UninstallText UninstPage UnRegDLL UnsafeStrCpy Var "
        "VIAddVersionKey VIFileVersion VIProductVersion WindowIcon WriteINIStr WriteRegBin "
        "WriteRegDWORD WriteRegExpandStr WriteRegMultiStr WriteRegNone WriteRegStr WriteUninstaller "
        "XPStyle !addincludedir !addplugindir !appendfile !assert !cd !define !delfile !echo !else "
        "!endif !error !execute !finalize !getdllversion !gettlbversion !if !ifdef !ifmacrodef "
        "!ifmacrondef !ifndef !include !insertmacro !macro !macroend !macroundef !makensis !packhdr "
        "!pragma !searchparse !searchreplace !system !tempfile !undef !uninstfinalize !verbose !warning")
NSIS_INSTRE2 = (
        "$0 $1 $2 $3 $4 $5 $6 $7 $8 $9 $R0 $R1 $R2 $R3 $R4 $R5 $R6 $R7 $R8 $R9 $ADMINTOOLS $APPDATA "
        "$CDBURN_AREA $CMDLINE $COMMONDESKTOP $COMMONFILES $COMMONFILES32 $COMMONFILES64 "
        "$COMMONLOCALAPPDATA $COMMONPROGRAMDATA $COMMONSMPROGRAMS $COMMONSTARTMENU $COMMONTEMPLATES "
        "$COOKIES $DESKTOP $DOCUMENTS $EXEDIR $EXEFILE $EXEPATH $FAVORITES $FONTS $HISTORY $HWNDPARENT "
        "$INSTDIR $INTERNET_CACHE $LANGUAGE $LOCALAPPDATA $MUSIC $NETHOOD $OUTDIR $PICTURES $PLUGINSDIR "
        "$PRINTHOOD $PROFILE $PROGRAMFILES $PROGRAMFILES32 $PROGRAMFILES64 $QUICKLAUNCH $RECENT "
        "$RESOURCES $RESOURCES_LOCALIZED $SENDTO $SMPROGRAMS $SMSTARTUP $STARTMENU $SYSDIR $TEMP "
        "$TEMPLATES $USERAPPDATA $USERDESKTOP $USERLOCALAPPDATA $USERSMPROGRAMS $USERSTARTMENU "
        "$USERTEMPLATES $VIDEOS $WINDIR $$ $\\n $\\r $\\t")
NSIS_TYPE1 = (
        "ARCHIVE CUR END FILE_ATTRIBUTE_ARCHIVE FILE_ATTRIBUTE_HIDDEN FILE_ATTRIBUTE_NORMAL "
        "FILE_ATTRIBUTE_OFFLINE FILE_ATTRIBUTE_READONLY FILE_ATTRIBUTE_SYSTEM FILE_ATTRIBUTE_TEMPORARY "
        "HIDDEN HKCC HKCR HKCU HKDD HKEY_CLASSES_ROOT HKEY_CURRENT_CONFIG HKEY_CURRENT_USER "
        "HKEY_DYN_DATA HKEY_LOCAL_MACHINE HKEY_PERFORMANCE_DATA HKEY_USERS HKLM HKPD HKU IDABORT "
        "IDCANCEL IDIGNORE IDNO IDOK IDRETRY IDYES MB_ABORTRETRYIGNORE MB_DEFBUTTON1 MB_DEFBUTTON2 "
        "MB_DEFBUTTON3 MB_DEFBUTTON4 MB_ICONEXCLAMATION MB_ICONINFORMATION MB_ICONQUESTION MB_ICONSTOP "
        "MB_OK MB_OKCANCEL MB_RETRYCANCEL MB_RIGHT MB_SETFOREGROUND MB_TOPMOST MB_USERICON MB_YESNO "
        "MB_YESNOCANCEL NORMAL OFFLINE READONLY SET SHCTX SW_HIDE SW_SHOWMAXIMIZED SW_SHOWMINIMIZED "
        "SW_SHOWNORMAL SYSTEM TEMPORARY all auto both bottom bzip2 checkbox colored current false force "
        "hide ifdiff ifnewer lastused leave left listonly lzma nevershow none normal off on pop push "
        "radiobuttons right show silent silentlog smooth textonly top true try zlib")

# Smalltalk host keywords (bundled Notepad++ langs.model.xml "smalltalk" language).
ST_KW = ("ifTrue: ifFalse: whileTrue: whileFalse: ifNil: ifNotNil: "
         "whileTrue whileFalse repeat isNil notNil")

# TeX keywords: slot 0 carries the bundled Notepad++ "tex" words plus the
# plain TeX control words; slots 1-6 are the ConTeXt interface lists
# (marker words per interface) used by the % interface=... detection.
TEX_KW1 = ("false inf nan true begin end section chapter documentclass "
           "newif input def frac item em type subject chapter")
TEX_KW2 = "hoofdstuk inwerp onderwerp plaats def"
TEX_KW3 = "chapter section subsection def"
TEX_KW4 = "kapitel abschnitt def"

# PostScript host keywords (bundled Notepad++ langs.model.xml "postscript" language).
PS_KW1 = ("$error = == FontDirectory StandardEncoding UserObjects abs add aload anchorsearch and arc "
          "arcn arcto array ashow astore atan awidthshow begin bind bitshift bytesavailable cachestatus "
          "ceiling charpath clear cleardictstack cleartomark clip clippath closefile closepath concat "
          "concatmatrix copy copypage cos count countdictstack countexecstack counttomark currentcmykcolor "
          "currentcolorspace currentdash currentdict currentfile currentflat currentfont currentgray "
          "currenthsbcolor currentlinecap currentlinejoin currentlinewidth currentmatrix currentmiterlimit "
          "currentpagedevice currentpoint currentrgbcolor currentscreen currenttransfer cvi cvlit cvn cvr "
          "cvrs cvs cvx def defaultmatrix definefont dict dictstack div dtransform dup echo end eoclip "
          "eofill eq erasepage errordict exch exec execstack executeonly executive exit exp false file "
          "fill findfont flattenpath floor flush flushfile for forall ge get getinterval grestore "
          "grestoreall gsave gt idetmatrix idiv idtransform if ifelse image imagemask index initclip "
          "initgraphics initmatrix inustroke invertmatrix itransform known kshow le length lineto ln load "
          "log loop lt makefont mark matrix maxlength mod moveto mul ne neg newpath noaccess nor not null "
          "nulldevice or pathbbox pathforall pop print prompt pstack put putinterval quit rand rcheck "
          "rcurveto read readhexstring readline readonly readstring rectstroke repeat resetfile restore "
          "reversepath rlineto rmoveto roll rotate round rrand run save scale scalefont search "
          "setblackgeneration setcachedevice setcachelimit setcharwidth setcolorscreen setcolortransfer "
          "setdash setflat setfont setgray sethsbcolor setlinecap setlinejoin setlinewidth setmatrix "
          "setmiterlimit setpagedevice setrgbcolor setscreen settransfer setvmthreshold show showpage sin "
          "sqrt srand stack start status statusdict stop stopped store string stringwidth stroke strokepath "
          "sub systemdict token transform translate true truncate type ueofill undefineresource userdict "
          "usertime version vmstatus wcheck where widthshow write writehexstring writestring xcheck xor")
PS_KW2 = ("GlobalFontDirectory ISOLatin1Encoding SharedFontDirectory UserObject arct colorimage cshow "
          "currentblackgeneration currentcacheparams currentcolor currentcolorrendering currentcolorscreen "
          "currentcolortransfer currentdevparams currentglobal currentgstate currenthmalftone "
          "currentobjectformat currentoverprint currentpacking currentpagedevice currentshared "
          "currentstrokeadjust currentsystemparams currentundercolorremoval currentuserparams "
          "defineresource defineuserobject deletefile execform execuserobject filenameforall fileposition "
          "filter findencoding findresource gcheck globaldict glyphshow gstate ineofill infill instroke "
          "inueofill inufill inustroke languagelevel makepattern packedarray printobject product realtime "
          "rectclip rectfill rectstroke renamefile resourceforall resourcestatus revision rootfont scheck "
          "selectfont serialnumber setbbox setcachedevice2 setcacheparams setcmykcolor setcolor "
          "setcolorrendering setcolorscreen setcolorspace setdevparams setfileposition setglobal setgstate "
          "sethalftone setobjectformat setoverprint setpacking setpagedevice setpattern setshared "
          "setstrokeadjust setsystemparams setucacheparams setundercolorremoval setuserparams "
          "setvmthreshold shareddict startjob uappend ucache ucachestatus ueofill ufill undef undefinefont "
          "undefineresource undefineuserobject upath ustroke ustrokepath vmreclaim writeobject xshow "
          "xyshow yshow")
PS_KW3 = "cliprestore clipsave composefont currentsmoothness findcolorrendering setsmoothness shfill"
PS_KW4 = (".begintransparencygroup .bytestring .charboxpath .currentblendmode .currentcurvejoin "
          ".dashpath .dicttomark .execn .filename .forceput .forceundef .knownget .makeoperator "
          ".setblendmode .setsafe .stringbreak .stringmatch .tempfile .type1decrypt .type1encrypt "
          "arccos arcsin copydevice copyscanlines currentdevice finddevice findlibfile flushpage "
          "getdeviceprops getenv makeimagedevice makewordimagedevice max min putdeviceprops setdevice")

# R host keywords (bundled Notepad++ langs.model.xml "r" language).
R_KW = ("break else F FALSE for function if in Inf NA NA_character_ NA_complex_ "
        "NA_integer_ NA_real_ NaN next NULL repeat T TRUE while")
R_KW2 = ("...elt ...length ...names ..getNamespace .amatch_bounds .amatch_costs "
         ".AtNames .axisPars .bincode .C .cache_class .Call .Call.graphics "
         ".check_tzones .checkHT .checkMFClasses .class2 .classEnv .clipPath "
         ".col .colMeans .colSums .Date .decode_numeric_version .defineGroup "
         ".Defunct .deparseOpts .Deprecated")
R_KW3 = ("..2dge .asmatrix .bdiag .C2nC .CR2RC .CR2T .dense2g .dense2kind "
         ".dense2m .dense2sparse .dense2sy .dense2v .diag.dsC .diag2dense "
         ".diag2mat .diag2sparse .diag2sT .diag2tT .diagN2U .diagU2N")

# Ada host keywords (bundled Notepad++ langs.model.xml "ada" language).
ADA_KW = ("abort abs abstract accept access aliased all and array at begin body case constant "
          "declare delay delta digits do else elsif end entry exception exit for function generic "
          "goto if in interface is limited loop mod new not null of or others out overriding "
          "package pragma private procedure protected raise range record rem renames requeue "
          "return reverse select separate some subtype synchronized tagged task terminate then "
          "type until use when while with xor")

# Matlab/Octave host keywords (bundled Notepad++ langs.model.xml).
MATLAB_KW = ("break case catch classdef continue else elseif end for function global if "
             "otherwise parfor persistent return switch try while")
OCTAVE_KW = MATLAB_KW

# Forth host keywords (bundled Notepad++ langs.model.xml "forth" language,
# trimmed to a representative subset per slot).
FORTH_CONTROL = "AGAIN BEGIN CASE DO ELSE ENDCASE ENDOF IF LOOP OF REPEAT THEN UNTIL WHILE [IF] [ELSE] [THEN] ?DO"
FORTH_KEYWORD = "DUP DROP ROT SWAP OVER @ ! 2DUP 2DROP 2SWAP NIP >R R> 2R@ 2R> 0= 0< SPACES KEY THROW CATCH ABORT */ 2* /MOD CELL+ CELLS MOVE HEX DECIMAL HOLD SIGN . U. IMMEDIATE EXIT RECURSE UNLOOP LEAVE ALLOT HERE MIN MAX TRUE FALSE AND OR SPACE CR EMIT TYPE DEPTH"
FORTH_DEFWORD = "VARIABLE CREATE : VALUE CONSTANT POINTER VOCABULARY"
FORTH_PREWORD1 = "CHAR [CHAR] POSTPONE TO ASCII"
FORTH_PREWORD2 = "REQUIRE"
FORTH_STRING = 'S\" ABORT\" Z\" .\" C\"'

# Lisp host keywords (bundled Notepad++ langs.model.xml "lisp" language).
LISP_KW1 = ("not defun princ eval apply funcall quote identity function complement backquote "
            "lambda set setq setf defmacro gensym symbol intern plist putprop hash array aref "
            "car cdr cons list append reverse nth member assoc subst remove length mapc mapcar "
            "mapcan nconc delete atom symbolp numberp boundp null listp consp minusp zerop "
            "plusp evenp oddp eq eql equal cond case and or let if prog progn go return do "
            "catch throw error break truncate float rem min max abs sin cos tan expt exp sqrt "
            "random logand logior logxor lognot integer nil")
LISP_KW2 = "t"

# Tcl host keywords (bundled Notepad++ langs.model.xml "tcl" language).
TCL_KW1 = (
          "after append apply array auto_execok auto_import auto_load "
          " auto_load_index auto_qualify auto_reset bgerror binary break "
          " catch cd chan clock close concat continue coroutine dde dict "
          " default else elseif encoding env eof error eval exec exit expr "
          " fblocked fconfigure fcopy file fileevent filename flush for "
          " foreach format gets glob global history http if incr info interp "
          " join lappend lassign lindex linsert list llength lmap load "
          " lrange lrepeat lreplace lreverse lsearch lset lsort memory my "
          " namespace next nextto oo::class oo::copy oo::define "
          " oo::objdefine oo::object open package parray pid pkg_mkIndex "
          " platform proc puts pwd read regexp registry regsub rename return "
          " scan seek self set socket source split string subst switch "
          " tailcall tclLog tclMacPkgSearch tclPkgSetup tclPkgUnknown tell "
          " then throw time trace try unknown unload unset update uplevel "
          " upvar variable vwait while yield yeildto zlib ")
TCL_KW2 = (
          "bell bind bindtags button canvas checkbutton console destroy "
          " entry event focus font frame grab grid image label labelframe "
          " listbox lower menu menubutton message option pack panedwindow "
          " place radiobutton raise scale scrollbar selection send spinbox "
          " text tk tkerror tkwait toplevel ttk::button ttk::checkbutton "
          " ttk::combobox ttk::entry ttk::frame ttk::intro ttk::label "
          " ttk::labeframe ttk::menubutton ttk::notebook ttk::panedwindow "
          " ttk::progressbar ttk::radiobutton ttk::scale ttk::scrollbar "
          " ttk::sizegrip ttk::spinbox ttk::style winfo wm ")
TCL_KW3 = (
          "@scope body class code common component configbody constructor "
          " define destructor hull import inherit itcl itk itk_component "
          " itk_initialize itk_interior itk_option iwidgets keep method "
          " private protected public ")
TCL_KW4 = (
          "tkButtonDown tkButtonEnter tkButtonInvoke tkButtonLeave "
          " tkButtonUp tkCancelRepeat tkCheckRadioInvoke tkDarken "
          " tkEntryAutoScan tkEntryBackspace tkEntryButton1 "
          " tkEntryClosestGap tkEntryInsert tkEntryKeySelect "
          " tkEntryMouseSelect tkEntryNextWord tkEntryPaste "
          " tkEntryPreviousWord tkEntrySeeInsert tkEntrySetCursor "
          " tkEntryTranspose tkEventMotifBindings tkFDGetFileTypes "
          " tkFirstMenu tkFocusGroup_Destroy tkFocusGroup_In "
          " tkFocusGroup_Out tkFocusOK tkListboxAutoScan "
          " tkListboxBeginExtend tkListboxBeginSelect tkListboxBeginToggle "
          " tkListboxCancel tkListboxDataExtend tkListboxExtendUpDown "
          " tkListboxMotion tkListboxSelectAll tkListboxUpDown tkMbButtonUp "
          " tkMbEnter tkMbLeave tkMbMotion tkMbPost tkMenuButtonDown "
          " tkMenuDownArrow tkMenuDup tkMenuEscape tkMenuFind tkMenuFindName "
          " tkMenuFirstEntry tkMenuInvoke tkMenuLeave tkMenuLeftArrow "
          " tkMenuMotion tkMenuNextEntry tkMenuNextMenu tkMenuRightArrow "
          " tkMenuUnpost tkMenuUpArrow tkMessageBox tkPostOverPoint "
          " tkRecolorTree tkRestoreOldGrab tkSaveGrabInfo tkScaleActivate "
          " tkScaleButton2Down tkScaleButtonDown tkScaleControlPress "
          " tkScaleDrag tkScaleEndDrag tkScaleIncrement tkScreenChanged "
          " tkScrollButton2Down tkScrollButtonDown tkScrollButtonUp "
          " tkScrollByPages tkScrollByUnits tkScrollDrag tkScrollEndDrag "
          " tkScrollSelect tkScrollStartDrag tkScrollToPos "
          " tkScrollTopBottom tkTabToWindow tkTearOffMenu tkTextAutoScan "
          " tkTextButton1 tkTextClosestGap tkTextInsert tkTextKeyExtend "
          " tkTextKeySelect tkTextNextPara tkTextNextPos tkTextNextWord "
          " tkTextPaste tkTextPrevPara tkTextPrevPos tkTextResetAnchor "
          " tkTextScrollPages tkTextSelectTo tkTextSetCursor tkTextTranspose "
          " tkTextUpDownLine tkTraverseToMenu tkTraverseWithinMenu tk_bisque "
          " tk_chooseColor tk_dialog tk_focusFollowsMouse tk_focusNext "
          " tk_focusPrev tk_getOpenFile tk_getSaveFile tk_messageBox "
          " tk_optionMenu tk_popup tk_setPalette tk_textCopy tk_textCut "
          " tk_textPaste ")
TCL_KW5 = (
          "expand ")

LISP_TEXT = (
    b"; Lisp demo\n"
    b"(defun factorial (n)\n"
    b"  \"Compute factorial.\"\n"
    b"  (if (<= n 1)\n"
    b"      1\n"
    b"      (* n (factorial (- n 1)))))\n"
    b"\n"
    b"(setq *special-var* \'hello)\n"
    b"(setq +other+ (list 1 2.5 -0x10 #x1F #o17 #b1010))\n"
    b"\n"
    b";; numbers and symbols\n"
    b"(+ 1 2 #\\A)                  ; character literal\n"
    b"#:keyword-symbol \'quoted-sym\n"
    b"`(back ,quote thing)\n"
    b"\n"
    b"#| multi-line\n"
    b"   comment |# (still code)\n"
    b"\n"
    b"(defun bad-id (x)\n"
    b"  (let ((str \"esc\\\"aped\") (ch \'a))\n"
    b"    (format t \"~A\" str)))\n"
)



# VHDL host keywords (bundled Notepad++ langs.model.xml "vhdl" language).
VHDL_KW1 = (
"access after alias all architecture array assert attribute begin "
"block body buffer bus case case? converse component configuration "
"constant designated_subtype disconnect downto else elsif end "
"entity exit file for force function generate generic group "
"guarded if impure in index inertial inout is label library "
"linkage literal loop map new next null of on open others out "
"package port postponed procedure process pure range record "
"register reject report return select severity shared signal "
"subtype then to transport type unaffected units until use "
"variable wait when while with assume assume_guarantee context "
"cover default fairness force parameter privat property protect "
"protected record reflect release restrict restrict_guarantee "
"sequence strong value view vmode vprop vunit ")
VHDL_KW2 = (
"abs and mod nand nor not or rem rol ror sla sll sra srl xnor xor ")
VHDL_KW3 = (
"left right low high ascending image value pos val succ pred "
"leftof rightof base range reverse_range length delayed stable "
"quiet transaction event active last_event last_active last_value "
"driving driving_value simple_name path_name instance_name minimum "
"maximum ")
VHDL_KW4 = (
"now readline read writeline write endfile resolved to_bit "
"to_bitvector to_stdulogic to_stdlogicvector to_stdulogicvector "
"to_x01 to_x01z to_UX01 rising_edge falling_edge is_x shift_left "
"shift_right rotate_left rotate_right resize to_integer "
"to_unsigned to_signed to_string to_bstring to_binarystring "
"to_ostring to_octalstring to_hstring to_hexstring std_match to_01 ")
VHDL_KW5 = (
"std ieee work standard textio std_logic_1164 std_logic_arith "
"std_logic_misc std_logic_signed std_logic_textio "
"std_logic_unsigned numeric_bit numeric_std math_complex math_real "
"vital_primitives vital_timing ")
VHDL_KW6 = (
"boolean boolean_vector bit character severity_level integer "
"integer_vector real real_vector time time_vector delay_length "
"natural positive string bit_vector file_open_kind "
"file_open_status line text side width std_ulogic "
"std_ulogic_vector std_logic std_logic_vector X01 X01Z UX01 UX01Z "
"unsigned signed unresolved_unsigned unresolved_signed u_unsigned "
"u_signed ")

CMAKE_KW1 = "add_custom_target add_definitions add_executable add_library add_subdirectory aux_source_directory build_command cmake_minimum_required cmake_policy configure_file create_test_sourcelist define_property else elseif enable_language enable_testing endforeach endfunction endif endmacro endwhile exec_program execute_process export function file find_file find_library find_package find_path find_program fltk_wrap_ui get_cmake_property get_directory_property get_filename_component get_property get_source_file_property get_target_property get_test_property include include_directories include_external_mspython include_regular_expression install link_directories list load_cache load_command macro mark_as_advanced math message option output_required_files project qt_wrap_cpp qt_wrap_ui remove_definitions return separate_arguments set set_directory_properties set_property set_source_files_properties set_target_properties set_tests_properties site_name source_group string target_link_libraries try_compile try_run variable_watch while build_name exec foreach it endsw"
CMAKE_KW2 = "CMAKE_CACHE_ARGS CMAKE_CURRENT_BINARY_DIR CMAKE_CURRENT_LIST_DIR CMAKE_CURRENT_SOURCE_DIR BOOL CACHE DIRECTORY FILES PATTERN EXCLUDE REGEX PROPERTIES VERSION SOVERSION RPATH DESTINATION COMPONENT FILES_MATCHING USE_SOURCE_PERMISSIONS OPTIONAL"

# Host keyword configuration for JavaScript/TypeScript, mirrored verbatim from
# the bundled Notepad++ reference (PowerEditor/src/langs.model.xml). Both
# languages are served by the cpp lexer (SCLEX_CPP) exactly as upstream
# Lexilla does: there is no dedicated JavaScript lexer module.
JS_HOST_KW = ("abstract async await boolean break byte case catch char class const continue "
              "debugger default delete do double else enum export extends final finally float "
              "for function goto if implements import in instanceof int interface let long "
              "native new null of package private protected public return short static super "
              "switch synchronized this throw throws transient try typeof var void volatile "
              "while with true false prototype yield")
TS_HOST_KW = ("abstract package symbol get module require set as declare type null NaN "
              "undefined from async await break case catch class const continue debugger "
              "default delete do else enum export extends finally for function if implements "
              "import in instanceof interface let new of private protected public return "
              "static super switch synchronized this throw try typeof var while with true "
              "false prototype yield")
TS_HOST_TYPE = "number string boolean void any bigint"

# C# host keywords (langs.model.xml "cs" language).
CS_HOST_KW = ("abstract add alias as ascending async await base break case catch checked "
              "continue default delegate descending do dynamic else event explicit extern "
              "false finally fixed for foreach from get global goto group if implicit in "
              "interface internal into is join let lock nameof namespace new null object "
              "operator orderby out override params partial private protected public readonly "
              "ref remove return sealed select set sizeof stackalloc switch this throw true "
              "try typeof unchecked unsafe using value virtual when where while yield")
CS_HOST_TYPE = ("bool byte char class const decimal double enum float int long nint nuint "
                "sbyte short static string struct uint ulong ushort var void")
# Java host keywords (langs.model.xml "java" language).
JAVA_HOST_KW = ("instanceof assert if else switch case default break goto return for while do "
                "continue new throw throws try catch finally this super extends implements "
                "permits import true false null")
JAVA_HOST_TYPE = ("abstract boolean byte char class const double enum final float int "
                  "interface long native non-sealed package private protected public sealed "
                  "short static strictfp synchronized transient var void volatile")
# Go host keywords (langs.model.xml "go" language).
GO_HOST_KW = ("break case chan const continue default defer else fallthrough for func go "
              "goto if import interface map package range return select struct switch type var")
GO_HOST_TYPE = ("ComplexType FloatType IntegerType Type Type1 any bool byte comparable "
                "complex128 complex64 float32 float64 int int16 int32 int64 int8 rune string "
                "uint uint16 uint32 uint64 uint8 uintptr")
GO_HOST_FUNC = ("_ false iota nil true append cap clear close complex copy delete imag len "
                "make max min new panic print println real recover")
# Objective-C host keywords (langs.model.xml "objc" language).
OBJC_HOST_KW = ("if else switch case default break goto return for while do continue typedef "
                "sizeof NULL self super nil NIL")
OBJC_HOST_KW2 = "interface implementation protocol end private protected public class selector encode defs"
OBJC_HOST_TYPE = ("void struct union enum char short int long double float signed unsigned "
                  "const static extern auto register volatile id Class SEL IMP BOOL")
OBJC_HOST_TYPE2 = "oneway in out inout bycopy byref"

# CoffeeScript host keywords (langs.model.xml "coffeescript" language).
CS_COFFEE_KW = ("new instanceof do return break continue throw for while until loop if else "
                "unless switch when then and or not is isnt in of by typeof delete where try "
                "catch finally prototype jQuery case default function var void with const let "
                "enum export import native class extends super constructor __hasProp __extends "
                "__slice __bind __indexOf")
CS_COFFEE_KW2 = ("false true yes no on off undefined null NaN Infinity")
CS_COFFEE_GLOBAL = ("Object Number Boolean Array String RegExp Function Date Math eval "
                    "setInterval clearInterval setTimeout clearTimeout isFinite isNaN "
                    "parseFloat parseInt escape unescape console encodeURI encodeURIComponent "
                    "decodeURI decodeURIComponent window document navigator location history "
                    "screen alert prompt process GLOBAL require exports")
# Zig keywords (lexilla test/examples/zig/SciTE.properties).
ZIG_KW = ("False None True _ and as assert async await break case class continue def del elif "
          "else except finally for from global if import in is lambda match nonlocal not or "
          "pass raise return try while with yield addrspace align allowzero and anyframe "
          "anytype asm async await break callconv catch comptime const continue defer else "
          "enum errdefer error export extern false fn for if inline linksection noalias "
          "noinline nosuspend null opaque or orelse packed pub resume return struct suspend "
          "switch test threadlocal true try undefined union unreachable usingnamespace var "
          "volatile while")
ZIG_KW_TYPES = ("anyerror anyopaque bool f128 f16 f32 f64 f80 i128 i16 i32 i64 i8 isize "
                "noreturn type u128 u16 u32 u64 u8 usize void")
ZIG_KW_TERTIARY = "Timestamp"
ZIG_KW_GLOBAL_TYPES = "Vec3"
# Magik SF keywords (crafted from the LexMagik.cxx word list descriptions;
# keywords are matched without the leading underscore, and the fold needs
# the end-words styled as containers/flow).
MAGIK_ACCESSORS = "self super thisthread global local"
MAGIK_PRAGMATICS = "pragma private"
MAGIK_CONTAINERS = "method endmethod block endblock proc endproc loop endloop"
MAGIK_FLOW = "if then elif else endif"
MAGIK_CHARACTERS = "space tab newline return"
MAGIK_FOLD_CONTAINERS = "method proc block if loop"
# KVIrc script keywords (crafted from the LexKVIrc.cxx word list
# descriptions; the primary list includes module words with '.' and
# alias namespaces with ':').
KVIRC_KW = ("if while foreach for switch case default break continue return echo eval halt "
            "try catch function alias set unset file.copy system::exec")
KVIRC_FUNCTION_KW = ("length lowercase uppercase substring find replace count keys values "
                     "array.size str.find")

# Hollywood host keywords (bundled N++ langs.model.xml "hollywood" language).

HOLLYWOOD_KW = (
    "and" "block" "break" "case" "const" "continue" "default" "dim" "dimstr" "do" "else"
    "elseif" "endblock" "endfunction" "endif" "endswitch" "fallthrough" "false" "for" "forever"
    "function" "global" "gosub" "goto" "if" "in" "label" "local" "next" "nil" "not" "or"
    "repeat" "return" "setvartype" "step" "switch" "then" "to" "true" "until" "wend" "while"
    "xor"
)

HOLLYWOOD_API = (
    "abs" "acos" "activatedisplay" "add" "addarctopath" "addboxtopath" "addcircletopath"
    "addellipsetopath" "addfontpath" "addiconimage" "addmove" "addstr" "addtab" "addtexttopath"
    "allocconsolecolor" "allocmem" "allocmemfrompointer" "allocmemfromvirtualfile"
    "allowbackslash" "appendpath" "arc" "arcdistortbrush" "argb" "arraytostr" "asc" "asin"
    "assert" "asyncdrawframe" "atan" "atan2" "barreldistortbrush" "base64str" "beep"
    "beepconsole" "beginanimstream" "begindoublebuffer" "beginmusicstream" "beginrefresh"
    "bgpictobrush" "binstr" "bitclear" "bitcomplement" "bitset" "bittest" "bitxor" "blue"
    "blurbrush" "box" "breakeventhandler" "breakwhilemouseon" "brushtobgpic" "brushtogray"
    "brushtomonochrome" "brushtopenarray" "brushtorgbarray" "byteasc" "bytechr" "bytelen"
    "byteoffset" "bytestrstr" "byteval" "calljavamethod" "cancelasyncdraw"
    "cancelasyncoperation" "canonizepath" "cast" "ceil" "changeapplicationicon"
    "changebrushtransparency" "changedirectory" "changedisplaymode" "changedisplaysize"
    "changeinterval" "charcoalbrush" "charoffset" "charwidth" "checkevent" "checkevents" "chr"
    "circle" "clearclipboard" "clearconsole" "clearconsolestyle" "clearevents" "clearinterval"
    "clearmove" "clearobjectdata" "clearpath" "clearscreen" "clearserialqueue" "cleartimeout"
    "closeamigaguide" "closeanim" "closeaudio" "closecatalog" "closeconnection" "closeconsole"
    "closedirectory" "closedisplay" "closefile" "closefont" "closemusic" "closepath"
    "closeregistrykey" "closeresourcemonitor" "closeserialport" "closeserver" "closeudpobject"
    "closevideo" "cls" "collectgarbage" "collision" "colorrequest" "comparedates" "comparestr"
    "compressfile" "concat" "configurejoystick" "consoleprint" "consoleprintchr"
    "consoleprintnr" "consoleprompt" "continueasyncoperation" "contrastbrush" "contrastpalette"
    "convertstr" "converttobrush" "copyanim" "copybgpic" "copybrush" "copyconsolewindow"
    "copyfile" "copylayer" "copymem" "copyobjectdata" "copypalette" "copypath" "copypens"
    "copysample" "copysprite" "copytable" "copytextobject" "cos" "countdirectoryentries"
    "countjoysticks" "countstr" "crc32" "crc32str" "createanim" "createbgpic"
    "createborderbrush" "createbrush" "createbutton" "createclipregion" "createconsolewindow"
    "createcoroutine" "createdirectory" "createdisplay" "createfile" "createfont"
    "creategradientbgpic" "creategradientbrush" "createicon" "createkeydown" "createlayer"
    "createlist" "createmenu" "createmusic" "createpalette" "createpointer" "createport"
    "createrainbowbgpic" "createregistrykey" "createrexxport" "createsample" "createserver"
    "createshadowbrush" "createshortcut" "createsprite" "createtextobject"
    "createtexturedbgpic" "createtexturedbrush" "createudpobject" "cropbrush" "ctrlcquit"
    "curveto" "cyclepalette" "datetotimestamp" "datetoutc" "debugoutput" "debugprint"
    "debugprintnr" "debugprompt" "debugstr" "debugval" "decomposeconsolechr" "decompressfile"
    "decreasepointer" "definevirtualfile" "definevirtualfilefromstring" "deg"
    "deletealphachannel" "deletebutton" "deleteconsolechr" "deleteconsoleline" "deletefile"
    "deletemask" "deleteprefs" "deselectmenuitem" "deserializetable" "directoryitems"
    "disableadvancedconsole" "disablebutton" "disableevent" "disablelayers" "disablelinehook"
    "disablemenuitem" "disableplugin" "disablevwait" "displayanimframe" "displaybgpic"
    "displaybgpicpart" "displaybgpicpartfx" "displaybrush" "displaybrushfx" "displaybrushpart"
    "displaysprite" "displaytextobject" "displaytextobjectfx" "displaytransitionfx"
    "displayvideoframe" "div" "domove" "downloadfile" "drawconsoleborder" "drawconsolebox"
    "drawconsolehline" "drawconsolevline" "drawpath" "dumpbuttons" "dumplayers" "dumpmem"
    "dumpvideo" "dumpvideotime" "edgebrush" "ellipse" "embossbrush" "emptystr"
    "enableadvancedconsole" "enablebutton" "enableevent" "enablelayers" "enablelinehook"
    "enablemenuitem" "enableplugin" "enablevwait" "end" "enddoublebuffer" "endianswap"
    "endrefresh" "endselect" "endswith" "eof" "eraseconsole" "error" "escapequit" "eval"
    "execute" "exists" "exitonerror" "exp" "extendbrush" "extractpalette" "fileattributes"
    "filelength" "filelines" "filepart" "filepos" "filerequest" "filesize" "filetostring"
    "fillmem" "fillmusicbuffer" "findstr" "finishanimstream" "finishasyncdraw"
    "finishmusicstream" "flashconsole" "flip" "flipbrush" "flipsprite" "floodfill" "floor"
    "flushfile" "flushmusicbuffer" "flushserialport" "fontrequest" "forcepathuse" "forcesound"
    "forcevideodriver" "forcevideomode" "foreach" "foreachi" "formatconsoleline" "formatdate"
    "formatnumber" "formatstr" "frac" "freeanim" "freebgpic" "freebrush" "freeclipregion"
    "freeconsolecolor" "freeconsolewindow" "freedisplay" "freeeventcache" "freeglyphcache"
    "freeicon" "freelayers" "freemem" "freemenu" "freemodule" "freepalette" "freepath"
    "freepointer" "freesample" "freesprite" "freetextobject" "frexp" "fullpath" "gammabrush"
    "gammapalette" "gcinfo" "getallocconsolecolor" "getanimframe" "getapplicationinfo"
    "getapplicationlist" "getasset" "getassignpaths" "getattribute" "getavailablefonts"
    "getbaudrate" "getbestpen" "getbrushlink" "getbrushpen" "getbulletcolor" "getcatalogstring"
    "getchannels" "getcharmaps" "getclipboard" "getcommandline" "getconnectionip"
    "getconnectionport" "getconnectionprotocol" "getconsolebackground" "getconsolechr"
    "getconsolecolor" "getconsolecontrolchr" "getconsolecursor" "getconsoleorigin"
    "getconsolesize" "getconsolestr" "getconsolestyle" "getconsolewindow" "getconstant"
    "getcoroutinestatus" "getcountryinfo" "getcurrentdirectory" "getcurrentpoint" "getdash"
    "getdatabits" "getdate" "getdatenum" "getdefaultadapter" "getdefaultencoding"
    "getdefaultloader" "getdirectoryentry" "getdisplaymodes" "getdtr" "getenv" "geterrorname"
    "geteventcode" "getfileargument" "getfileattributes" "getfillrule" "getfillstyle"
    "getflowcontrol" "getfontcolor" "getfontstyle" "getformstyle" "getfpslimit" "getfreepen"
    "getfrontscreen" "gethostname" "geticonproperties" "getitem" "getkerningpair" "getkey"
    "getlanguageinfo" "getlasterror" "getlayeratpos" "getlayergroupmembers" "getlayergroups"
    "getlayerpen" "getlayerstyle" "getlinecap" "getlinejoin" "getlinewidth" "getlocaleinfo"
    "getlocalinterfaces" "getlocalip" "getlocalport" "getlocalprotocol" "getmacaddress"
    "getmemoryinfo" "getmempointer" "getmemstring" "getmetatable" "getmiterlimit" "getmonitors"
    "getmusicsample" "getobjectdata" "getobjects" "getobjecttype" "getpalettepen" "getparity"
    "getpathextents" "getpatternposition" "getpen" "getplugins" "getprogramdirectory"
    "getprograminfo" "getpubscreens" "getrandomcolor" "getrandomfx" "getrawarguments"
    "getrealcolor" "getrts" "getsampledata" "getserializemode" "getshortcutpath"
    "getsongposition" "getstartdirectory" "getstopbits" "getsystemcountry" "getsysteminfo"
    "getsystemlanguage" "gettempfilename" "gettime" "gettimer" "gettimestamp" "gettimezone"
    "gettype" "getversion" "getvideoframe" "getvolumeinfo" "getvolumename" "getweekday"
    "grabdesktop" "green" "grouplayer" "hasitem" "haveconsole" "havefreechannel" "haveitem"
    "haveobject" "haveobjectdata" "haveplugin" "haverexxport" "havevolume" "hexstr"
    "hideconsolecursor" "hidedisplay" "hidekeyboard" "hidelayer" "hidelayerfx" "hidepointer"
    "hidescreen" "hypot" "ignorecase" "iif" "imagerequest" "increasepointer" "initconsolecolor"
    "inkeystr" "insertconsolechr" "insertconsoleline" "insertconsolestr" "insertitem"
    "insertlayer" "insertsample" "insertstr" "installeventhandler" "int" "intersection"
    "invertalphachannel" "invertbrush" "invertmask" "invertpalette" "ipairs" "isabsolutepath"
    "isalnum" "isalpha" "isanim" "isbrushempty" "ischannelplaying" "iscntrl" "isdigit"
    "isdirectory" "isfinite" "isgraph" "isinf" "iskeydown" "isleftmouse" "islower"
    "ismenuitemdisabled" "ismenuitemselected" "ismidmouse" "ismodule" "ismusic"
    "ismusicplaying" "isnan" "isnil" "isonline" "ispathempty" "ispicture" "isprint" "ispunct"
    "isrightmouse" "issample" "issampleplaying" "issound" "isspace" "istableempty" "isunicode"
    "isupper" "isvideo" "isvideoplaying" "isxdigit" "joyaxisx" "joyaxisy" "joyaxisz"
    "joybutton" "joydir" "joyfire" "joyhat" "layerexists" "layergroupexists" "layertoback"
    "layertofront" "ld" "ldexp" "leftmousequit" "leftstr" "legacycontrol" "limit" "line"
    "lineto" "listitems" "listrequest" "ln" "loadanim" "loadanimframe" "loadbgpic" "loadbrush"
    "loadicon" "loadmodule" "loadpalette" "loadplugin" "loadprefs" "loadsample" "loadsprite"
    "locate" "log" "lowerstr" "makebutton" "makeconsolechr" "makedate" "makedirectory"
    "makehostpath" "matchpattern" "matrix2d" "max" "md5" "md5str" "memtotable" "mergelayers"
    "midstr" "min" "mixbrush" "mixrgb" "mixsample" "mod" "modifyanimframes" "modifybutton"
    "modifykeydown" "modifylayerframes" "modulatebrush" "modulatepalette" "monitordirectory"
    "mousex" "mousey" "moveanim" "movebrush" "moveconsolewindow" "movedisplay" "movefile"
    "movelayer" "movepointer" "movesprite" "movetextobject" "moveto" "mul" "nearlyequal"
    "nextdirectoryentry" "nextframe" "nextitem" "nextregistrykeyentry" "normalizepath" "nprint"
    "oilpaintbrush" "openamigaguide" "openanim" "openaudio" "opencatalog" "openconnection"
    "openconsole" "opendirectory" "opendisplay" "openfile" "openfont" "openmusic"
    "openregistrykey" "openresourcemonitor" "openserialport" "openurl" "openvideo" "pack"
    "padnum" "pairs" "palettetogray" "parsedate" "pathitems" "pathpart" "pathrequest"
    "pathtobrush" "patternfindstr" "patternfindstrdirect" "patternfindstrshort"
    "patternreplacestr" "pauselayer" "pausemodule" "pausemusic" "pausetimer" "pausevideo"
    "peek" "peekclipboard" "penarraytobrush" "performselector" "permissionrequest"
    "perspectivedistortbrush" "pi" "pixelatebrush" "playanim" "playanimdisk" "playlayer"
    "playmodule" "playmusic" "playsample" "playsubsong" "playvideo" "plot" "poke"
    "polardistortbrush" "pollserialqueue" "polygon" "popupmenu" "pow" "print" "quantizebrush"
    "rad" "raiseonerror" "rasterizebrush" "rawdiv" "rawequal" "rawget" "rawset"
    "readbrushpixel" "readbyte" "readbytes" "readchr" "readconsolekey" "readconsolestr"
    "readdirectory" "readfloat" "readfunction" "readint" "readline" "readmem" "readpen"
    "readpixel" "readregistrykey" "readserialdata" "readshort" "readstring" "readtable"
    "receivedata" "receiveudpdata" "recordaudio" "red" "reducealphachannel" "refreshconsole"
    "refreshdisplay" "refreshlayer" "relcurveto" "rellineto" "relmoveto" "remapbrush"
    "removebrushpalette" "removebutton" "removeiconimage" "removeitem" "removekeydown"
    "removelayer" "removelayerfx" "removelayers" "removesprite" "removesprites" "rename"
    "renderlayer" "repeatstr" "replacecolors" "replacestr" "resetkeystates" "resettabs"
    "resettimer" "resolvehostname" "resumecoroutine" "resumelayer" "resumemodule" "resumemusic"
    "resumetimer" "resumevideo" "reversefindstr" "reversestr" "rewinddirectory" "rgb"
    "rgbarraytobrush" "rightstr" "rnd" "rndf" "rndseed" "rndstrong" "rol" "ror" "rotatebrush"
    "rotatelayer" "rotatetextobject" "round" "rt" "run" "runcallback" "runrexxscript" "sar"
    "saveanim" "savebrush" "saveicon" "savemusic" "savepalette" "saveprefs" "savesample"
    "savesnapshot" "scaleanim" "scalebgpic" "scalebrush" "scalelayer" "scalesprite"
    "scaletextobject" "scrollconsole" "seek" "seeklayer" "seekmusic" "seekvideo"
    "selectalphachannel" "selectanim" "selectbgpic" "selectbrush" "selectconsolewindow"
    "selectdisplay" "selectlayer" "selectmask" "selectmenuitem" "selectpalette"
    "sendapplicationmessage" "senddata" "sendmessage" "sendrexxcommand" "sendudpdata"
    "sepiatonebrush" "serializetable" "setallocconsolecolor" "setalphaintensity"
    "setanimframedelay" "setattribute" "setbaudrate" "setborderpen" "setbrushdepth"
    "setbrushpalette" "setbrushpen" "setbrushtransparency" "setbrushtransparentpen"
    "setbulletcolor" "setbulletpen" "setchannelvolume" "setclipboard" "setclipregion"
    "setconsolebackground" "setconsolecolor" "setconsolecursor" "setconsoleoptions"
    "setconsolestyle" "setconsoletitle" "setcxkey" "setcycletable" "setdash" "setdatabits"
    "setdefaultadapter" "setdefaultencoding" "setdefaultloader" "setdepth"
    "setdisplayattributes" "setdithermode" "setdrawpen" "setdrawtagsdefault" "setdtr" "setenv"
    "seteventtimeout" "setfileattributes" "setfileencoding" "setfillrule" "setfillstyle"
    "setflowcontrol" "setfont" "setfontcolor" "setfontstyle" "setformstyle" "setfpslimit"
    "setgradientpalette" "seticonproperties" "setinterval" "setiomode" "setlayeranchor"
    "setlayerborder" "setlayerdepth" "setlayerfilter" "setlayerlight" "setlayername"
    "setlayerpalette" "setlayerpen" "setlayershadow" "setlayerstyle" "setlayertint"
    "setlayertransparency" "setlayertransparentpen" "setlayervolume" "setlayerzpos"
    "setlinecap" "setlinejoin" "setlinewidth" "setlistitems" "setmargins" "setmaskmode"
    "setmastervolume" "setmetatable" "setmiterlimit" "setmusicvolume" "setnetworkprotocol"
    "setnetworktimeout" "setobjectdata" "setpalette" "setpalettedepth" "setpalettemode"
    "setpalettepen" "setpalettetransparentpen" "setpanning" "setparity" "setpen" "setpitch"
    "setpointer" "setrts" "setscreentitle" "setserializemode" "setserializeoptions"
    "setshadowpen" "setspritezpos" "setstandardiconimage" "setstandardpalette" "setstopbits"
    "setsubtitle" "settimeout" "settimerelapse" "settitle" "settransparentpen"
    "settransparentthreshold" "settrayicon" "settraymenu" "setvectorengine" "setvideoposition"
    "setvideosize" "setvideovolume" "setvolume" "setwbicon" "sgn" "sha1" "sha1str"
    "sharpenbrush" "shl" "showconsolecursor" "showdirectory" "showdisplay" "showkeyboard"
    "showlayer" "showlayerfx" "shownotification" "showpointer" "showringhiomessage"
    "showscreen" "showtoast" "shr" "sin" "sleep" "solarizebrush" "solarizepalette" "sort"
    "splitstr" "sqrt" "startconsolecolormode" "startpath" "startsubpath" "startswith"
    "starttimer" "stopchannel" "stoplayer" "stopmodule" "stopmusic" "stopsample" "stoptimer"
    "stopvideo" "stringrequest" "stringtofile" "stripstr" "strlen" "strstr" "strtoarray" "sub"
    "swaplayers" "swirlbrush" "systemrequest" "tableitems" "tabletomem" "tan" "textextent"
    "textheight" "textout" "textwidth" "timerelapsed" "timestamptodate" "tintbrush"
    "tintpalette" "tohostname" "toip" "tonumber" "tostring" "touchconsolewindow" "touserdata"
    "transformbox" "transformbrush" "transformlayer" "transformpoint" "transformtextobject"
    "translatelayer" "translatepath" "trimbrush" "trimstr" "undefinevirtualstringfile" "undo"
    "undofx" "ungrouplayer" "unleftstr" "unmidstr" "unpack" "unrightstr" "unsetenv"
    "uploadfile" "upperstr" "usecarriagereturn" "usefont" "useformattags" "utctodate" "val"
    "validatedate" "validatestr" "vibrate" "vwait" "wait" "waitevent" "waitkey" "waitkeydown"
    "waitleftmouse" "waitmidmouse" "waitmusicend" "waitpatternposition" "waitrightmouse"
    "waitsampleend" "waitsongposition" "waittimer" "waterripplebrush" "whilekeydown"
    "whilemousedown" "whilemouseon" "whilerightmousedown" "wrap" "writeanimframe"
    "writebrushpixel" "writebyte" "writebytes" "writechr" "writefloat" "writefunction"
    "writeint" "writeline" "writemem" "writemusicstream" "writepen" "writeregistrykey"
    "writeserialdata" "writeshort" "writestring" "writetable" "yieldcoroutine"
)

HOLLYWOOD_PLUGIN_API = (
    "ahx.setplayingtime" "cairo.context" "cairo.fontface" "cairo.fontoptions" "cairo.glyphs"
    "cairo.imagesurface" "cairo.imagesurfacefrombrush" "cairo.matrix" "cairo.matrixidentity"
    "cairo.path" "cairo.patternforsurface" "cairo.patternlinear" "cairo.patternmesh"
    "cairo.patternradial" "cairo.patternrgb" "cairo.patternrgba" "cairo.pdfsurface"
    "cairo.pdfversiontostring" "cairo.region" "cairo.scaledfont" "cairo.statustostring"
    "cairo.svgsurface" "cairo.svgversiontostring" "cairo.toyfontface" "cairo.version"
    "caps.freeimage" "caps.getimageinfo" "caps.gettrack" "caps.loadimage" "gl.accum"
    "gl.alphafunc" "gl.aretexturesresident" "gl.arrayelement" "gl.begin" "gl.bindtexture"
    "gl.bitmap" "gl.bitmapfrombrush" "gl.blendfunc" "gl.calllist" "gl.calllists" "gl.clear"
    "gl.clearaccum" "gl.clearcolor" "gl.cleardepth" "gl.clearindex" "gl.clearstencil"
    "gl.clipplane" "gl.color" "gl.colormask" "gl.colormaterial" "gl.colorpointer"
    "gl.copypixels" "gl.copyteximage" "gl.copytexsubimage" "gl.cullface" "gl.deletelists"
    "gl.deletetextures" "gl.depthfunc" "gl.depthmask" "gl.depthrange" "gl.disable"
    "gl.disableclientstate" "gl.drawarrays" "gl.drawbuffer" "gl.drawelements" "gl.drawpixels"
    "gl.drawpixelsfrombrush" "gl.drawpixelsraw" "gl.edgeflag" "gl.edgeflagpointer" "gl.enable"
    "gl.enableclientstate" "gl.end" "gl.endlist" "gl.evalcoord" "gl.evalmesh" "gl.evalpoint"
    "gl.feedbackbuffer" "gl.finish" "gl.flush" "gl.fog" "gl.freedata" "gl.freefeedbackbuffer"
    "gl.freeselectbuffer" "gl.frontface" "gl.frustum" "gl.genlists" "gl.gentextures" "gl.get"
    "gl.getarray" "gl.getclipplane" "gl.getcurrentcontext" "gl.geterror" "gl.getlight"
    "gl.getmap" "gl.getmaterial" "gl.getpixelmap" "gl.getpointer" "gl.getpolygonstipple"
    "gl.getselectbuffer" "gl.getstring" "gl.gettexenv" "gl.gettexgen" "gl.getteximage"
    "gl.getteximageraw" "gl.getteximagetobrush" "gl.gettexlevelparameter" "gl.gettexparameter"
    "gl.hint" "gl.index" "gl.indexmask" "gl.indexpointer" "gl.initnames" "gl.interleavedarrays"
    "gl.isenabled" "gl.islist" "gl.istexture" "gl.light" "gl.lightmodel" "gl.linestipple"
    "gl.linewidth" "gl.listbase" "gl.loadidentity" "gl.loadmatrix" "gl.loadname" "gl.logicop"
    "gl.map" "gl.mapgrid" "gl.material" "gl.matrixmode" "gl.multmatrix" "gl.newdata"
    "gl.newlist" "gl.normal" "gl.normalpointer" "gl.ortho" "gl.passthrough" "gl.pixelmap"
    "gl.pixelstore" "gl.pixeltransfer" "gl.pixelzoom" "gl.pointsize" "gl.polygonmode"
    "gl.polygonoffset" "gl.polygonstipple" "gl.popattrib" "gl.popclientattrib" "gl.popmatrix"
    "gl.popname" "gl.prioritizetextures" "gl.pushattrib" "gl.pushclientattrib" "gl.pushmatrix"
    "gl.pushname" "gl.rasterpos" "gl.readbuffer" "gl.readpixels" "gl.readpixelsraw"
    "gl.readpixelstobrush" "gl.rect" "gl.rendermode" "gl.rotate" "gl.scale" "gl.scissor"
    "gl.selectbuffer" "gl.setcurrentcontext" "gl.shademodel" "gl.stencilfunc" "gl.stencilmask"
    "gl.stencilop" "gl.texcoord" "gl.texcoordpointer" "gl.texenv" "gl.texgen" "gl.teximage"
    "gl.teximage1d" "gl.teximage2d" "gl.teximagefrombrush" "gl.texparameter" "gl.texsubimage"
    "gl.texsubimage1d" "gl.texsubimage2d" "gl.texsubimagefrombrush" "gl.translate" "gl.vertex"
    "gl.vertexpointer" "gl.viewport" "glfw.getjoystickaxes" "glfw.getjoystickbuttons"
    "glfw.getjoystickname" "glfw.joystickpresent" "glu.build1dmipmaps" "glu.build2dmipmaps"
    "glu.buildmipmaps" "glu.buildmipmapsfrombrush" "glu.errorstring" "glu.getstring"
    "glu.lookat" "glu.newnurbsrenderer" "glu.newquadric" "glu.ortho2d" "glu.perspective"
    "glu.pickmatrix" "glu.project" "glu.scaleimage" "glu.scaleimageraw" "glu.unproject"
    "htex.setfontconfig" "htex.setoutputmode" "httpstreamer.setconfig" "hurl.easy" "hurl.form"
    "hurl.multi" "hurl.share" "hurl.url" "hurl.version" "hurl.versioninfo" "moai.createapp"
    "moai.createdialog" "moai.createobject" "moai.domethod" "moai.freeapp" "moai.freedialog"
    "moai.freeimage" "moai.freeobject" "moai.get" "moai.haveobject" "moai.notify"
    "moai.request" "moai.set" "moai.updateimage" "pango.__getrc" "pango.attribute"
    "pango.attrlist" "pango.context" "pango.coverage" "pango.extentstopixels"
    "pango.fontdescription" "pango.fontmap" "pango.getdefaultfontmap"
    "pango.getdefaultlanguage" "pango.glyphstring" "pango.gravityformatrix"
    "pango.gravityforscript" "pango.gravityforscriptandwidth" "pango.gravitytorotation"
    "pango.item" "pango.language" "pango.layout" "pango.matrix" "pango.matrixidentity"
    "pango.setdefaultfontmap" "pango.setfontconfig" "pango.shape" "pango.shapefull"
    "pango.tabarray" "pango.tabarraywithpositions" "pango.version" "pdf.closedocument"
    "pdf.createdocument" "pdf.devicetopage" "pdf.findnext" "pdf.findprev" "pdf.findstart"
    "pdf.freepage" "pdf.getbookmarks" "pdf.getboundedtext" "pdf.getbrush"
    "pdf.getbrushfrompage" "pdf.getcharbox" "pdf.getcharindexatpos" "pdf.getcharorigin"
    "pdf.getcropbox" "pdf.getfindresult" "pdf.getlasterror" "pdf.getmediabox" "pdf.getmetatext"
    "pdf.getobjecttype" "pdf.getpagelabel" "pdf.getpagelen" "pdf.getpagelinks" "pdf.getrects"
    "pdf.gettext" "pdf.getversion" "pdf.ispdf" "pdf.loadpage" "pdf.opendocument"
    "pdf.pagetodevice" "sdl.clearerror" "sdl.enableoffscreenrender" "sdl.forcejoystickmode"
    "sdl.getaxis" "sdl.getball" "sdl.getbutton" "sdl.getcurrentrenderdriver"
    "sdl.getcurrentvideodriver" "sdl.geterror" "sdl.gethat" "sdl.getjoysticks" "sdl.getnumaxes"
    "sdl.getnumballs" "sdl.getnumbuttons" "sdl.getnumhats" "sdl.getrenderdrawblendmode"
    "sdl.getrenderdrawcolor" "sdl.getrendereroutputsize" "sdl.gettexturealphamod"
    "sdl.gettextureblendmode" "sdl.gettexturecolormod" "sdl.getversion" "sdl.isgamecontroller"
    "sdl.renderclear" "sdl.rendercopy" "sdl.renderdrawline" "sdl.renderdrawpoint"
    "sdl.renderdrawrect" "sdl.renderfillrect" "sdl.rendergetcliprect"
    "sdl.rendergetlogicalsize" "sdl.rendergetscale" "sdl.rendergetviewport" "sdl.renderpresent"
    "sdl.rendersetcliprect" "sdl.rendersetlogicalsize" "sdl.rendersetscale"
    "sdl.rendersetviewport" "sdl.setrenderdrawblendmode" "sdl.setrenderdrawcolor"
    "sdl.setrendertarget" "sdl.setscalequality" "sdl.settextinputrect" "sdl.settexturealphamod"
    "sdl.settextureblendmode" "sdl.settexturecolormod" "sdl.setwindowfullscreen"
    "sdl.starttextinput" "sdl.stoptextinput" "sid.setlightmode" "sid.setmodel"
    "sid.setplayingtime" "sid.setstereo" "soundfx.processsample" "soundfx.setverbosity"
    "sqlite3.__newindex" "sqlite3.complete" "sqlite3.open" "sqlite3.open_memory"
    "sqlite3.temp_directory" "sqlite3.version" "testplugin.add" "testplugin.div"
    "testplugin.mul" "testplugin.printstr" "testplugin.sub" "xad.closearchive"
    "xad.extractfile" "xad.getfileatindex" "xad.getfileattributes" "xad.getobjecttype"
    "xad.locatefile" "xad.openarchive" "xad.setdefaultpassword" "xlsx.addsheet"
    "xlsx.cellrange" "xlsx.clearcellformula" "xlsx.clearcellvalue" "xlsx.close" "xlsx.create"
    "xlsx.deleteproperty" "xlsx.deletesheet" "xlsx.getcellformula" "xlsx.getcellreference"
    "xlsx.getcellvalue" "xlsx.getcolumncount" "xlsx.getcolumnwidth" "xlsx.getobjecttype"
    "xlsx.getproperty" "xlsx.getrowcount" "xlsx.getrowheight" "xlsx.getsheetcount"
    "xlsx.getsheetindex" "xlsx.getsheetname" "xlsx.getsheettype" "xlsx.getsheetvisibility"
    "xlsx.havecellformula" "xlsx.hidecolumn" "xlsx.hiderow" "xlsx.iscolumnhidden"
    "xlsx.isrowhidden" "xlsx.issheetactive" "xlsx.issheetselected" "xlsx.movesheet" "xlsx.open"
    "xlsx.save" "xlsx.saveas" "xlsx.setcellformula" "xlsx.setcellvalue" "xlsx.setcolumnwidth"
    "xlsx.setdefaultsheet" "xlsx.setproperty" "xlsx.setrowheight" "xlsx.setsheetactive"
    "xlsx.setsheetname" "xlsx.setsheetselected" "xlsx.setsheetvisibility"
    "xlsx.usesharedstrings" "xml.createparser" "xmp.setplayingtime" "zip.adddirectory"
    "zip.addfile" "zip.closearchive" "zip.deletefile" "zip.extractfile" "zip.getfileatindex"
    "zip.getfileattributes" "zip.getfilecomment" "zip.getobjecttype" "zip.locatefile"
    "zip.openarchive" "zip.renamefile" "zip.setdefaultpassword" "zip.setfilecomment"
    "zip.setfilecompression" "zip.setfileencryption" "zip.setfiletime"
)

HOLLYWOOD_PLUGIN_METHODS = (
    "addbuffer" "addcolorstoprgb" "addcolorstoprgba" "addcontent" "addfile" "addfiles"
    "addhandle" "addoutline" "addpage" "addpagelabel" "addpart" "addsmask" "addstream"
    "appendpath" "arc" "arcnegative" "atlastline" "attachfile" "beginpatch" "begintext"
    "bettermatch" "change" "changed" "circle" "clip" "clipextents" "clippreserve" "close"
    "closepath" "closepatheofillstroke" "closepathfillstroke" "closepathstroke" "concat"
    "containspoint" "containsrectangle" "contextchanged" "copy" "copypage" "copypath"
    "copypathflat" "createcircleannot" "createcontext" "createdestination" "createextgstate"
    "createforrectangle" "createfreetextannot" "createhighlightannot" "createimagefrombrush"
    "createimagefrommem" "createlineannot" "createlinkannot" "createoutline" "createpopupannot"
    "createprojectionannot" "createsimilar" "createsimilarimage" "createsquareannot"
    "createsquigglyannot" "createstampannot" "createstrikeoutannot" "createtextannot"
    "createtextmarkupannot" "createunderlineannot" "createurilinkannot" "createwidgetannot"
    "curveto" "curveto2" "curveto3" "data" "describe" "describewithabsolutesize" "devicetouser"
    "devicetouserdistance" "drawimage" "dup" "easy" "ellipse" "encoder" "endpatch" "endpath"
    "endtext" "eoclip" "eofill" "eofillstroke" "equal" "errorunderlinepath" "escape"
    "executexobject" "extents" "extentsrange" "filedata" "filename" "fill" "fillextents"
    "fillpreserve" "fillstroke" "finish" "flush" "fontextents" "foreach" "free" "free" "get"
    "get" "getalignment" "getantialias" "getapproximatecharwidth" "getapproximatedigitwidth"
    "getascent" "getattributes" "getautodir" "getbase" "getbasedir" "getbasegravity"
    "getbaseline" "getbbox" "getbitspercomponent" "getbytetype" "getcallbacks" "getcapheight"
    "getcharactercount" "getcharextents" "getcharspace" "getclusterextents" "getcmykfill"
    "getcmykstroke" "getcolorspace" "getcolorstopcount" "getcolorstoprgba" "getcontent"
    "getcontext" "getcontrolpoint" "getcornercolorrgba" "getcoverage" "getctm"
    "getcurrentencoder" "getcurrentfont" "getcurrentfontsize" "getcurrentpage"
    "getcurrentpoint" "getcurrentpos" "getcurrenttextpos" "getcursorpos" "getdash"
    "getdashcount" "getdata" "getdescent" "getdeviceoffset" "getdevicescale" "getdocumentunit"
    "getellipsize" "getencoder" "getencodingname" "geterror" "geterrordetail" "getextend"
    "getextents" "getfacename" "getfallbackresolution" "getfamily" "getfillingcolorspace"
    "getfillrule" "getfilter" "getflat" "getfont" "getfontdescription" "getfontface"
    "getfontmap" "getfontmatrix" "getfontname" "getfontoptions" "getfontscalefactor"
    "getfontscalefactors" "getfonttype" "getformat" "getfragment" "getglyphextents"
    "getglyphstring" "getgmode" "getgravity" "getgravityhint" "getgrayfill" "getgraystroke"
    "getgrouptarget" "getgstatedepth" "getheight" "gethintmetrics" "gethintstyle"
    "gethorizontalscaling" "gethost" "getindent" "getindex" "getinfo" "getinfo_appconnect_time"
    "getinfo_appconnect_time_t" "getinfo_cainfo" "getinfo_capath" "getinfo_certinfo"
    "getinfo_condition_unmet" "getinfo_connect_time" "getinfo_connect_time_t"
    "getinfo_content_length_download" "getinfo_content_length_download_t"
    "getinfo_content_length_upload" "getinfo_content_length_upload_t" "getinfo_content_type"
    "getinfo_cookielist" "getinfo_effective_method" "getinfo_effective_url" "getinfo_filetime"
    "getinfo_ftp_entry_path" "getinfo_header_size" "getinfo_http_connectcode"
    "getinfo_http_version" "getinfo_httpauth_avail" "getinfo_lastsocket" "getinfo_local_ip"
    "getinfo_local_port" "getinfo_namelookup_time" "getinfo_namelookup_time_t"
    "getinfo_num_connects" "getinfo_os_errno" "getinfo_pretransfer_time"
    "getinfo_pretransfer_time_t" "getinfo_primary_ip" "getinfo_primary_port" "getinfo_protocol"
    "getinfo_proxy_error" "getinfo_proxy_ssl_verifyresult" "getinfo_proxyauth_avail"
    "getinfo_redirect_count" "getinfo_redirect_time" "getinfo_redirect_time_t"
    "getinfo_redirect_url" "getinfo_referer" "getinfo_request_size" "getinfo_response_code"
    "getinfo_retry_after" "getinfo_rtsp_client_cseq" "getinfo_rtsp_cseq_recv"
    "getinfo_rtsp_server_cseq" "getinfo_rtsp_session_id" "getinfo_scheme"
    "getinfo_size_download" "getinfo_size_download_t" "getinfo_size_upload"
    "getinfo_size_upload_t" "getinfo_speed_download" "getinfo_speed_download_t"
    "getinfo_speed_upload" "getinfo_speed_upload_t" "getinfo_ssl_engines"
    "getinfo_ssl_verifyresult" "getinfo_starttransfer_time" "getinfo_starttransfer_time_t"
    "getinfo_total_time" "getinfo_total_time_t" "getinfoattr" "getitem" "getiter" "getjustify"
    "getlanguage" "getlayout" "getlayoutextents" "getline" "getlinearpoints" "getlinecap"
    "getlinecount" "getlineextents" "getlinejoin" "getlinereadonly" "getlines" "getlinespacing"
    "getlinesreadonly" "getlinewidth" "getlineyrange" "getlogattrs" "getlogicalwidths"
    "getmatrix" "getmetrics" "getmimedata" "getmiterlimit" "getname" "getoperator" "getoptions"
    "getpagebyindex" "getpagelayout" "getpagemode" "getpassword" "getpatchcount" "getpath"
    "getpixelextents" "getpixelsize" "getport" "getposition" "getpositionsinpixels" "getquery"
    "getradialcircles" "getrange" "getrectangle" "getreferencecount" "getresolution" "getrgba"
    "getrgbfill" "getrgbstroke" "getroundglyphpositions" "getrun" "getrunextents"
    "getrunreadonly" "getruns" "getsamplestring" "getscaledfont" "getscalematrix" "getscheme"
    "getscripts" "getserial" "getsetfields" "getsingleparagraphmode" "getsize"
    "getsizeisabsolute" "getslant" "getsource" "getspacing" "getstretch"
    "getstrikethroughposition" "getstrikethroughthickness" "getstrokingcolorspace" "getstyle"
    "getsubpixelorder" "getsurface" "gettab" "gettabs" "gettarget" "gettext" "gettextleading"
    "gettextmatrix" "gettextrenderingmode" "gettextrise" "gettolerance" "gettransmatrix"
    "gettype" "getunderlineposition" "getunderlinethickness" "getunicode" "getunicodewidth"
    "getunknownglyphscount" "geturl" "getuser" "getvalue" "getvariant" "getvariations"
    "getviewerpreference" "getweight" "getwidth" "getwordspace" "getwrap" "getwritingmode"
    "getxheight" "getxranges" "getzoneid" "glyphextents" "glyphpath" "glyphstringpath"
    "grestore" "gsave" "haschar" "hascurrentpoint" "hash" "hasshowtextglyphs" "headers"
    "identitymatrix" "inclip" "includesscript" "indextolinex" "indextopos" "indextox" "infill"
    "inforead" "init" "initidentity" "initrotate" "initscale" "inittranslate" "insert"
    "insertbefore" "insertpage" "instroke" "intersect" "intersectrectangle" "invert"
    "isellipsized" "isempty" "ismonospace" "isnull" "issynthesized" "isvariable" "iswrapped"
    "itemize" "layoutlinepath" "layoutpath" "lineto" "listfaces" "listfamilies" "listsizes"
    "loadfont" "loadfontset" "loadjpegimage" "loadpngimage" "loadrawimage" "loadttfont"
    "loadtype1font" "markdirty" "markdirtyrectangle" "mask" "masksurface" "matches"
    "measuretext" "merge" "mime" "movecursorvisually" "movetextpos" "moveto" "movetonextline"
    "multiply" "name" "newpath" "newsubpath" "nextchar" "nextcluster" "nextline" "nextrun"
    "numrectangles" "paint" "paintwithalpha" "pangocontext" "pangolayout" "parse" "pathextents"
    "pause" "perform" "popgroup" "popgrouptosource" "pushgroup" "pushgroupwithcontent"
    "rectangle" "recv" "reference" "relcurveto" "rellineto" "relmoveto" "removehandle" "reset"
    "resetclip" "reseterror" "resize" "restore" "restricttoversion" "rotate" "save"
    "savetofile" "scale" "selectfontface" "send" "set" "setabsolutesize" "setalignment"
    "setalphafill" "setalphastroke" "setantialias" "setattributes" "setautodir" "setbase"
    "setbasedir" "setbasegravity" "setblendmode" "setborderstyle" "setcharspace" "setcmykcolor"
    "setcmykfill" "setcmykstroke" "setcolormask" "setcompressionmode" "setcontrolpoint"
    "setcornercolorrgb" "setcornercolorrgba" "setcurrentencoder" "setdash" "setdata"
    "setdestination" "setdeviceoffset" "setdevicescale" "setdocumentunit" "setellipsize"
    "setencoding" "setencryptionmode" "setextend" "setextgstate" "setfallbackresolution"
    "setfamily" "setfillrule" "setfilter" "setfit" "setfitb" "setfitbh" "setfitbv" "setfith"
    "setfitr" "setfitv" "setflat" "setfontandsize" "setfontdescription" "setfontface"
    "setfontmap" "setfontmatrix" "setfontoptions" "setfontsize" "setfragment"
    "setfreetextannot2pointcalloutline" "setfreetextannot3pointcalloutline"
    "setfreetextannotdefaultstyle" "setfreetextannotlineendingstyle" "setglyphstring"
    "setgravity" "setgravityhint" "setgraycolor" "setgrayfill" "setgraystroke" "setheight"
    "sethintmetrics" "sethintstyle" "sethorizontalscaling" "sethost" "setindent" "setinfoattr"
    "setinfodateattr" "setitem" "setjustify" "setlanguage" "setlineannotcaption"
    "setlineannotleader" "setlineannotposition" "setlinecap" "setlinejoin" "setlinespacing"
    "setlinewidth" "setlinkannotborderstyle" "setlinkannothighlightmode" "setmarkup"
    "setmarkupannotcloudeffect" "setmarkupannotcreationdate" "setmarkupannotintent"
    "setmarkupannotinteriorcmykcolor" "setmarkupannotinteriorgraycolor"
    "setmarkupannotinteriorrgbcolor" "setmarkupannotinteriortransparent" "setmarkupannotpopup"
    "setmarkupannotquadpoints" "setmarkupannotrectdiff" "setmarkupannotsubject"
    "setmarkupannottitle" "setmarkupannottransparency" "setmarkupwithaccel" "setmaskimage"
    "setmatrix" "setmetadata" "setmimedata" "setmiterlimit" "setnocolor" "setopenaction"
    "setopened" "setoperator" "setopt" "setopt_abstract_unix_socket" "setopt_accept_encoding"
    "setopt_accepttimeout_ms" "setopt_address_scope" "setopt_altsvc" "setopt_altsvc_ctrl"
    "setopt_append" "setopt_autoreferer" "setopt_aws_sigv4" "setopt_buffersize"
    "setopt_ca_cache_timeout" "setopt_cainfo" "setopt_cainfo_blob" "setopt_capath"
    "setopt_certinfo" "setopt_chunk_bgn_function" "setopt_chunk_end_function"
    "setopt_chunk_length_penalty_size" "setopt_connect_only" "setopt_connect_to"
    "setopt_connecttimeout" "setopt_connecttimeout_ms" "setopt_content_length_penalty_size"
    "setopt_cookie" "setopt_cookiefile" "setopt_cookiejar" "setopt_cookielist"
    "setopt_cookiesession" "setopt_crlf" "setopt_crlfile" "setopt_curlu" "setopt_customrequest"
    "setopt_debugfunction" "setopt_default_protocol" "setopt_dirlistonly"
    "setopt_disallow_username_in_url" "setopt_dns_cache_timeout" "setopt_dns_interface"
    "setopt_dns_local_ip4" "setopt_dns_local_ip6" "setopt_dns_servers"
    "setopt_dns_shuffle_addresses" "setopt_dns_use_global_cache" "setopt_doh_ssl_verifyhost"
    "setopt_doh_ssl_verifypeer" "setopt_doh_ssl_verifystatus" "setopt_doh_url"
    "setopt_egdsocket" "setopt_expect_100_timeout_ms" "setopt_failonerror" "setopt_filetime"
    "setopt_fnmatch_function" "setopt_followlocation" "setopt_forbid_reuse"
    "setopt_fresh_connect" "setopt_ftp_account" "setopt_ftp_alternative_to_user"
    "setopt_ftp_create_missing_dirs" "setopt_ftp_filemethod" "setopt_ftp_response_timeout"
    "setopt_ftp_skip_pasv_ip" "setopt_ftp_ssl_ccc" "setopt_ftp_use_eprt" "setopt_ftp_use_epsv"
    "setopt_ftp_use_pret" "setopt_ftpport" "setopt_ftpsslauth" "setopt_gssapi_delegation"
    "setopt_happy_eyeballs_timeout_ms" "setopt_haproxyprotocol" "setopt_header"
    "setopt_headerfunction" "setopt_headeropt" "setopt_hsts" "setopt_hsts_ctrl"
    "setopt_hstsreadfunction" "setopt_hstswritefunction" "setopt_http_content_decoding"
    "setopt_http_transfer_decoding" "setopt_http_version" "setopt_http09_allowed"
    "setopt_http200aliases" "setopt_httpauth" "setopt_httpget" "setopt_httpheader"
    "setopt_httppost" "setopt_httpproxytunnel" "setopt_ignore_content_length"
    "setopt_infilesize" "setopt_infilesize_large" "setopt_interface" "setopt_ipresolve"
    "setopt_issuercert" "setopt_issuercert_blob" "setopt_keep_sending_on_error"
    "setopt_keypasswd" "setopt_krblevel" "setopt_localport" "setopt_localportrange"
    "setopt_login_options" "setopt_low_speed_limit" "setopt_low_speed_time" "setopt_mail_auth"
    "setopt_mail_from" "setopt_mail_rcpt" "setopt_mail_rcpt_allowfails"
    "setopt_max_concurrent_streams" "setopt_max_host_connections" "setopt_max_pipeline_length"
    "setopt_max_recv_speed_large" "setopt_max_send_speed_large" "setopt_max_total_connections"
    "setopt_maxage_conn" "setopt_maxconnects" "setopt_maxfilesize" "setopt_maxfilesize_large"
    "setopt_maxlifetime_conn" "setopt_maxredirs" "setopt_mime_options" "setopt_mimepost"
    "setopt_netrc" "setopt_netrc_file" "setopt_new_directory_perms" "setopt_new_file_perms"
    "setopt_nobody" "setopt_noprogress" "setopt_noproxy" "setopt_nosignal" "setopt_password"
    "setopt_path_as_is" "setopt_pinnedpublickey" "setopt_pipelining"
    "setopt_pipelining_server_bl" "setopt_pipelining_site_bl" "setopt_pipewait" "setopt_port"
    "setopt_post" "setopt_postfields" "setopt_postquote" "setopt_postredir" "setopt_pre_proxy"
    "setopt_prequote" "setopt_prereqfunction" "setopt_progressfunction" "setopt_protocols"
    "setopt_protocols_str" "setopt_proxy" "setopt_proxy_cainfo" "setopt_proxy_cainfo_blob"
    "setopt_proxy_capath" "setopt_proxy_crlfile" "setopt_proxy_issuercert"
    "setopt_proxy_issuercert_blob" "setopt_proxy_keypasswd" "setopt_proxy_pinnedpublickey"
    "setopt_proxy_service_name" "setopt_proxy_ssl_cipher_list" "setopt_proxy_ssl_options"
    "setopt_proxy_ssl_verifyhost" "setopt_proxy_ssl_verifypeer" "setopt_proxy_sslcert"
    "setopt_proxy_sslcert_blob" "setopt_proxy_sslcerttype" "setopt_proxy_sslkey"
    "setopt_proxy_sslkey_blob" "setopt_proxy_sslkeytype" "setopt_proxy_sslversion"
    "setopt_proxy_tlsauth_password" "setopt_proxy_tlsauth_type" "setopt_proxy_tlsauth_username"
    "setopt_proxy_transfer_mode" "setopt_proxyauth" "setopt_proxyheader" "setopt_proxypassword"
    "setopt_proxyport" "setopt_proxytype" "setopt_proxyusername" "setopt_proxyuserpwd"
    "setopt_put" "setopt_quick_exit" "setopt_quote" "setopt_random_file" "setopt_range"
    "setopt_readfunction" "setopt_redir_protocols" "setopt_redir_protocols_str"
    "setopt_referer" "setopt_request_target" "setopt_resolve" "setopt_resolver_start_function"
    "setopt_resume_from" "setopt_resume_from_large" "setopt_rtsp_client_cseq"
    "setopt_rtsp_request" "setopt_rtsp_server_cseq" "setopt_rtsp_session_id"
    "setopt_rtsp_stream_uri" "setopt_rtsp_transport" "setopt_sasl_authzid" "setopt_sasl_ir"
    "setopt_seekfunction" "setopt_service_name" "setopt_share" "setopt_socketfunction"
    "setopt_socks5_auth" "setopt_socks5_gssapi_nec" "setopt_socks5_gssapi_service"
    "setopt_ssh_auth_types" "setopt_ssh_compression" "setopt_ssh_host_public_key_md5"
    "setopt_ssh_host_public_key_sha256" "setopt_ssh_hostkeyfunction" "setopt_ssh_knownhosts"
    "setopt_ssh_private_keyfile" "setopt_ssh_public_keyfile" "setopt_ssl_cipher_list"
    "setopt_ssl_ec_curves" "setopt_ssl_enable_alpn" "setopt_ssl_enable_npn"
    "setopt_ssl_falsestart" "setopt_ssl_options" "setopt_ssl_sessionid_cache"
    "setopt_ssl_verifyhost" "setopt_ssl_verifypeer" "setopt_ssl_verifystatus" "setopt_sslcert"
    "setopt_sslcert_blob" "setopt_sslcerttype" "setopt_sslengine" "setopt_sslengine_default"
    "setopt_sslkey" "setopt_sslkey_blob" "setopt_sslkeytype" "setopt_sslversion"
    "setopt_stream_depends" "setopt_stream_depends_e" "setopt_stream_weight"
    "setopt_suppress_connect_headers" "setopt_tcp_fastopen" "setopt_tcp_keepalive"
    "setopt_tcp_keepidle" "setopt_tcp_keepintvl" "setopt_tcp_nodelay" "setopt_telnetoptions"
    "setopt_tftp_blksize" "setopt_tftp_no_options" "setopt_timecondition" "setopt_timeout"
    "setopt_timeout_ms" "setopt_timerfunction" "setopt_timevalue" "setopt_timevalue_large"
    "setopt_tls13_ciphers" "setopt_tlsauth_password" "setopt_tlsauth_type"
    "setopt_tlsauth_username" "setopt_trailerfunction" "setopt_transfer_encoding"
    "setopt_transfertext" "setopt_unix_socket_path" "setopt_unrestricted_auth" "setopt_unshare"
    "setopt_upkeep_interval_ms" "setopt_upload" "setopt_upload_buffersize" "setopt_url"
    "setopt_use_ssl" "setopt_useragent" "setopt_username" "setopt_userpwd" "setopt_verbose"
    "setopt_wildcardmatch" "setopt_writefunction" "setopt_ws_options" "setopt_xoauth2_bearer"
    "setoptions" "setpagelabel" "setpagelayout" "setpagemode" "setpagesconfiguration"
    "setpassword" "setpassword" "setpath" "setpermission" "setpopupannotopened" "setport"
    "setquery" "setrange" "setresolution" "setrgbcolor" "setrgbfill" "setrgbstroke" "setrotate"
    "setroundglyphpositions" "setscaledfont" "setscheme" "setshaperenderer"
    "setsingleparagraphmode" "setsize" "setslideshow" "setsource" "setsourcergb"
    "setsourcergba" "setsourcesurface" "setspacing" "setstretch" "setstyle" "setsubpixelorder"
    "settab" "settabs" "settext" "settextannoticon" "settextannotopened" "settextleading"
    "settextmatrix" "settextrenderingmode" "settextrise" "setthumbnailsize" "settolerance"
    "seturl" "setuser" "setvariant" "setvariations" "setviewerpreference" "setweight"
    "setwidth" "setwordspace" "setwrap" "setxyz" "setzoneid" "setzoom" "showerrorunderline"
    "showglyphitem" "showglyphs" "showglyphstring" "showlayout" "showlayoutline" "showpage"
    "showtext" "showtextnextline" "socketaction" "splice" "split" "status" "stop" "stroke"
    "strokeextents" "strokepreserve" "subparts" "subtract" "subtractrectangle"
    "supportsmimetype" "tagbegin" "tagend" "textextents" "textout" "textpath" "textrect"
    "textwidth" "timeout" "tobrush" "tofilename" "tostring" "transform" "transformdistance"
    "transformpixelrectangle" "transformpoint" "transformrectangle" "translate" "type"
    "unescape" "union" "unionrectangle" "unsetfields" "unsetopt"
    "unsetopt_abstract_unix_socket" "unsetopt_accept_encoding" "unsetopt_accepttimeout_ms"
    "unsetopt_address_scope" "unsetopt_altsvc" "unsetopt_altsvc_ctrl" "unsetopt_append"
    "unsetopt_autoreferer" "unsetopt_aws_sigv4" "unsetopt_buffersize"
    "unsetopt_ca_cache_timeout" "unsetopt_cainfo" "unsetopt_cainfo_blob" "unsetopt_capath"
    "unsetopt_certinfo" "unsetopt_chunk_bgn_function" "unsetopt_chunk_end_function"
    "unsetopt_connect_only" "unsetopt_connect_to" "unsetopt_connecttimeout"
    "unsetopt_connecttimeout_ms" "unsetopt_cookie" "unsetopt_cookiefile" "unsetopt_cookiejar"
    "unsetopt_cookielist" "unsetopt_cookiesession" "unsetopt_crlf" "unsetopt_crlfile"
    "unsetopt_curlu" "unsetopt_customrequest" "unsetopt_debugfunction"
    "unsetopt_default_protocol" "unsetopt_dirlistonly" "unsetopt_disallow_username_in_url"
    "unsetopt_dns_cache_timeout" "unsetopt_dns_interface" "unsetopt_dns_local_ip4"
    "unsetopt_dns_local_ip6" "unsetopt_dns_servers" "unsetopt_dns_shuffle_addresses"
    "unsetopt_dns_use_global_cache" "unsetopt_doh_ssl_verifyhost" "unsetopt_doh_ssl_verifypeer"
    "unsetopt_doh_ssl_verifystatus" "unsetopt_doh_url" "unsetopt_egdsocket"
    "unsetopt_expect_100_timeout_ms" "unsetopt_failonerror" "unsetopt_filetime"
    "unsetopt_fnmatch_function" "unsetopt_followlocation" "unsetopt_forbid_reuse"
    "unsetopt_fresh_connect" "unsetopt_ftp_account" "unsetopt_ftp_alternative_to_user"
    "unsetopt_ftp_create_missing_dirs" "unsetopt_ftp_filemethod"
    "unsetopt_ftp_response_timeout" "unsetopt_ftp_skip_pasv_ip" "unsetopt_ftp_ssl_ccc"
    "unsetopt_ftp_use_eprt" "unsetopt_ftp_use_epsv" "unsetopt_ftp_use_pret" "unsetopt_ftpport"
    "unsetopt_ftpsslauth" "unsetopt_gssapi_delegation" "unsetopt_happy_eyeballs_timeout_ms"
    "unsetopt_haproxyprotocol" "unsetopt_header" "unsetopt_headerfunction" "unsetopt_headeropt"
    "unsetopt_hsts" "unsetopt_hsts_ctrl" "unsetopt_hstsreadfunction"
    "unsetopt_hstswritefunction" "unsetopt_http_content_decoding"
    "unsetopt_http_transfer_decoding" "unsetopt_http_version" "unsetopt_http09_allowed"
    "unsetopt_http200aliases" "unsetopt_httpauth" "unsetopt_httpget" "unsetopt_httpheader"
    "unsetopt_httppost" "unsetopt_httpproxytunnel" "unsetopt_ignore_content_length"
    "unsetopt_infilesize" "unsetopt_infilesize_large" "unsetopt_interface" "unsetopt_ipresolve"
    "unsetopt_issuercert" "unsetopt_issuercert_blob" "unsetopt_keep_sending_on_error"
    "unsetopt_keypasswd" "unsetopt_krblevel" "unsetopt_localport" "unsetopt_localportrange"
    "unsetopt_login_options" "unsetopt_low_speed_limit" "unsetopt_low_speed_time"
    "unsetopt_mail_auth" "unsetopt_mail_from" "unsetopt_mail_rcpt"
    "unsetopt_mail_rcpt_allowfails" "unsetopt_max_recv_speed_large"
    "unsetopt_max_send_speed_large" "unsetopt_maxage_conn" "unsetopt_maxconnects"
    "unsetopt_maxfilesize" "unsetopt_maxfilesize_large" "unsetopt_maxlifetime_conn"
    "unsetopt_maxredirs" "unsetopt_mime_options" "unsetopt_mimepost" "unsetopt_netrc"
    "unsetopt_netrc_file" "unsetopt_new_directory_perms" "unsetopt_new_file_perms"
    "unsetopt_nobody" "unsetopt_noprogress" "unsetopt_noproxy" "unsetopt_nosignal"
    "unsetopt_password" "unsetopt_path_as_is" "unsetopt_pinnedpublickey" "unsetopt_pipewait"
    "unsetopt_port" "unsetopt_post" "unsetopt_postfields" "unsetopt_postquote"
    "unsetopt_postredir" "unsetopt_pre_proxy" "unsetopt_prequote" "unsetopt_prereqfunction"
    "unsetopt_progressfunction" "unsetopt_protocols" "unsetopt_protocols_str" "unsetopt_proxy"
    "unsetopt_proxy_cainfo" "unsetopt_proxy_cainfo_blob" "unsetopt_proxy_capath"
    "unsetopt_proxy_crlfile" "unsetopt_proxy_issuercert" "unsetopt_proxy_issuercert_blob"
    "unsetopt_proxy_keypasswd" "unsetopt_proxy_pinnedpublickey" "unsetopt_proxy_service_name"
    "unsetopt_proxy_ssl_cipher_list" "unsetopt_proxy_ssl_options"
    "unsetopt_proxy_ssl_verifyhost" "unsetopt_proxy_ssl_verifypeer" "unsetopt_proxy_sslcert"
    "unsetopt_proxy_sslcert_blob" "unsetopt_proxy_sslcerttype" "unsetopt_proxy_sslkey"
    "unsetopt_proxy_sslkey_blob" "unsetopt_proxy_sslkeytype" "unsetopt_proxy_sslversion"
    "unsetopt_proxy_tlsauth_password" "unsetopt_proxy_tlsauth_type"
    "unsetopt_proxy_tlsauth_username" "unsetopt_proxy_transfer_mode" "unsetopt_proxyauth"
    "unsetopt_proxyheader" "unsetopt_proxypassword" "unsetopt_proxyport" "unsetopt_proxytype"
    "unsetopt_proxyusername" "unsetopt_proxyuserpwd" "unsetopt_put" "unsetopt_quick_exit"
    "unsetopt_quote" "unsetopt_random_file" "unsetopt_range" "unsetopt_readfunction"
    "unsetopt_redir_protocols" "unsetopt_redir_protocols_str" "unsetopt_referer"
    "unsetopt_request_target" "unsetopt_resolve" "unsetopt_resolver_start_function"
    "unsetopt_resume_from" "unsetopt_resume_from_large" "unsetopt_rtsp_client_cseq"
    "unsetopt_rtsp_request" "unsetopt_rtsp_server_cseq" "unsetopt_rtsp_session_id"
    "unsetopt_rtsp_stream_uri" "unsetopt_rtsp_transport" "unsetopt_sasl_authzid"
    "unsetopt_sasl_ir" "unsetopt_seekfunction" "unsetopt_service_name" "unsetopt_share"
    "unsetopt_socks5_auth" "unsetopt_socks5_gssapi_nec" "unsetopt_socks5_gssapi_service"
    "unsetopt_ssh_auth_types" "unsetopt_ssh_compression" "unsetopt_ssh_host_public_key_md5"
    "unsetopt_ssh_host_public_key_sha256" "unsetopt_ssh_hostkeyfunction"
    "unsetopt_ssh_knownhosts" "unsetopt_ssh_private_keyfile" "unsetopt_ssh_public_keyfile"
    "unsetopt_ssl_cipher_list" "unsetopt_ssl_ec_curves" "unsetopt_ssl_enable_alpn"
    "unsetopt_ssl_enable_npn" "unsetopt_ssl_falsestart" "unsetopt_ssl_options"
    "unsetopt_ssl_sessionid_cache" "unsetopt_ssl_verifyhost" "unsetopt_ssl_verifypeer"
    "unsetopt_ssl_verifystatus" "unsetopt_sslcert" "unsetopt_sslcert_blob"
    "unsetopt_sslcerttype" "unsetopt_sslengine" "unsetopt_sslengine_default" "unsetopt_sslkey"
    "unsetopt_sslkey_blob" "unsetopt_sslkeytype" "unsetopt_sslversion"
    "unsetopt_stream_depends" "unsetopt_stream_depends_e" "unsetopt_stream_weight"
    "unsetopt_suppress_connect_headers" "unsetopt_tcp_fastopen" "unsetopt_tcp_keepalive"
    "unsetopt_tcp_keepidle" "unsetopt_tcp_keepintvl" "unsetopt_tcp_nodelay"
    "unsetopt_telnetoptions" "unsetopt_tftp_blksize" "unsetopt_tftp_no_options"
    "unsetopt_timecondition" "unsetopt_timeout" "unsetopt_timeout_ms" "unsetopt_timevalue"
    "unsetopt_timevalue_large" "unsetopt_tls13_ciphers" "unsetopt_tlsauth_password"
    "unsetopt_tlsauth_type" "unsetopt_tlsauth_username" "unsetopt_trailerfunction"
    "unsetopt_transfer_encoding" "unsetopt_transfertext" "unsetopt_unix_socket_path"
    "unsetopt_unrestricted_auth" "unsetopt_upkeep_interval_ms" "unsetopt_upload"
    "unsetopt_upload_buffersize" "unsetopt_url" "unsetopt_use_ssl" "unsetopt_useragent"
    "unsetopt_username" "unsetopt_userpwd" "unsetopt_verbose" "unsetopt_wildcardmatch"
    "unsetopt_writefunction" "unsetopt_ws_options" "unsetopt_xoauth2_bearer" "update"
    "updatecontext" "updatelayout" "upkeep" "usecnsencodings" "usecnsfonts" "usecntencodings"
    "usecntfonts" "usejpencodings" "usejpfonts" "usekrencodings" "usekrfonts" "usertodevice"
    "usertodevicedistance" "useutfencodings" "wait" "writetopng" "xor" "xorrectangle"
    "xtoindex" "xytoindex"
)

# Take Command host keywords (lexilla test/examples/tcmd/SciTE.properties,
# extended with the DO/IFF/SWITCH/TEXT block keywords used by FoldTCMDDoc).
TCMD_KW = ("echo else endif endiff endlocal eq goto if iff quit set setlocal then "
           "do enddo switch endswitch text endtext")

# ECL keywords crafted from the LexECL.cxx word list usage (kw0 primary,
# kw2 block keywords consulted by FoldEclDoc, kw3 value types matched with
# trailing digits/underscores stripped, kw6 doxygen tags matched with the
# leading marker stripped).
ECL_KW = ("and any as assert at between build case catch cluster compressed concat "
          "const count csv dataset default dedupe dictionary display do else end entity "
          "except exists export extends false fetch file filter first flat for from "
          "global group guard hash having if import in joined keep keyed last left let "
          "limit load local lookup map match new no noop not null of on only option or "
          "order outer parse partition pipe preserve primary procedure promote pull "
          "quote recordof reduce reject repeat result return returns right rows scan "
          "select self set shared skip sort std stored summary table then this to "
          "token trim true typeof update validate valuetable var when where which "
          "while with within workunit")
ECL_KW_SECONDARY = "ascii diff edit find graph history keydiff lex logical math meta persist regex str text versioning"
ECL_KW_BLOCK = "record transform type function module service interface ifblock macro beginc++ endmacro endc++ end"
ECL_KW_TYPES = "integer real boolean string qstring varstring unicode data set decimal"
ECL_KW4 = "blob utf8 format graphic"
ECL_KW5 = "abs ceil floor exp ln log power random sqrt sin cos"
ECL_KW6 = "param return author since example deprecated throws"

# OPAL keywords and sorts crafted from the LexOpal.cxx word list usage
# (classification is case sensitive).
OPAL_KW = ("and assert check data def derived else external fi forall free fun if "
           "implementation import in instance inspect lazy let not only or otherwise "
           "pred proc realize seq signature struct then theory where while")
OPAL_SORTS = "array bool char int list nat option real seq string void"

# Nix host keywords (lexilla test/examples/nix/SciTE.properties).
NIX_KW1 = "assert else if in inherit let or rec then with"
NIX_KW2 = "false null true"
NIX_KW3 = ("abort add addDrvOutputDependencies all any attrNames attrValues baseNameOf "
           "bitAnd bitOr bitXor break builtins catAttrs ceil compareVersions "
           "concatLists concatMap concatStringsSep convertHash currentSystem "
           "currentTime deepSeq derivation dirOf div elem elemAt fetchClosure "
           "fetchGit fetchTarball fetchTree fetchurl filter filterSource findFile "
           "flakeRefToString floor foldl' fromJSON fromTOML functionArgs genList "
           "genericClosure getAttr getContext getEnv getFlake groupBy hasAttr "
           "hasContext hashFile hashString head import intersectAttrs isAttrs isBool "
           "isFloat isFunction isInt isList isNull isPath isString langVersion length "
           "lessThan listToAttrs map mapAttrs match mul nixPath nixVersion outputOf "
           "parseDrvName parseFlakeRef partition path pathExists placeholder readDir "
           "readFile readFileType removeAttrs replaceStrings seq sort split "
           "splitVersion storeDir storePath stringLength sub substring tail throw "
           "toFile toJSON toPath toString toXML trace traceVerbose tryEval typeOf "
           "unsafeDiscardOutputDependency unsafeDiscardStringContext warn "
           "zipAttrsWith")
NIX_KW4 = "runCommand"

# MySQL keyword lists (the Notepad++ host configuration ships no dedicated
# mysql language, so these lists are crafted for the lexer's nine slots;
# slot 8 "User Keywords 3" cannot be set through the fixture harness).
MYSQL_KW_MAJOR = ("accessible account action add after against all alter analyze and as asc asensitive "
                  "before begin between bigint binary blob both by call cascade case change char character "
                  "check collate column condition constraint continue convert create cross current_date "
                  "current_time current_timestamp current_user cursor database databases day_hour day_minute "
                  "day_second declare default delayed delete desc describe distinct distinctrow div double "
                  "drop dual each else elseif enclosed escaped exists exit explain false fetch float float4 "
                  "float8 for force foreign from fulltext grant group having high_priority hour_minute "
                  "hour_second if ignore in index infile inner inout insensitive insert int int1 int2 int3 "
                  "int4 int8 integer interval into is iterate join key keys kill leading leave left limit "
                  "linear lines load localtime localtimestamp lock longblob longtext loop low_priority "
                  "match maxvalue mediumblob mediumint mediumtext middleint minute_second mod modifies natural "
                  "not no_write_to_binlog null numeric on optimize option optionally or order out outer outfile "
                  "precision primary procedure purge range read reads read_write real references regexp release "
                  "rename repeat replace require resignal restrict return revoke right rlike schema schemas "
                  "select sensitive separator set show signal smallint spatial specific sql sql_big_result "
                  "sql_calc_found_rows sql_small_result ssl starting straight_join terminated then tinyblob "
                  "tinyint tinytext to trailing trigger true undo union unique unlock unsigned update usage "
                  "use utc_date utc_time utc_timestamp values varbinary varchar varcharacter varying when "
                  "where while with write year_month zerofill")
MYSQL_KW_KEYWORDS = ("ascii auto_increment bdb berkeleydb btree charset check collation column_format "
                     "comment compressed connection data directory disable discard do dumpfile enable "
                     "end engine exchange exists fields first fixed flush found_rows global hash heap "
                     "host hosts identify insert_method install last less local logs master max_rows "
                     "min_rows no none offset one partition partitions password persistent plugins "
                     "port privileges process profile profiles query quick rebuild recovery rename "
                     "repair restore row_format rows schema session shutdown socket soname status table "
                     "tables temporary terminator than truncate type uncommitted uninstall upgrade "
                     "user value variables view warnings without work wrapper xa x509")
MYSQL_KW_OBJECTS = ("column columns constraint database databases event events foreign function functions "
                    "index indexes key keys procedure procedures schema schemas sequence table tables "
                    "trigger triggers view views")
MYSQL_KW_FUNCTIONS = ("abs acos adddate addtime aes_decrypt aes_encrypt any_value ascii asin atan atan2 avg "
                      "bin bin_to_uuid cast ceil ceiling char_length character_length coalesce coercibility "
                      "compress concat concat_ws conv convert_tz cos cot count crc32 curdate current_date "
                      "current_time current_timestamp current_user curtime date date_add date_format "
                      "date_sub datediff day dayname dayofmonth dayofweek dayofyear degrees elt exp "
                      "export_set extract field find_in_set floor format found_rows from_base64 from_days "
                      "from_unixtime get_format greatest group_concat hex hour if ifnull inet_aton "
                      "inet_ntoa insert instr is_free_lock is_used_lock last_day last_insert_id lcase least "
                      "left length ln load_file localtimestamp locate log log10 log2 lower lpad ltrim "
                      "make_set makedate maketime max md5 microsecond mid min minute month monthname now "
                      "nullif oct octet_length ord period_add period_diff pi position pow power quarter "
                      "quote radians rand random_bytes release_all_locks release_lock repeat replace "
                      "reverse right roles round row_count rpad rtrim schema sec_to_time second session_user "
                      "sha1 sha2 sign sin sleep soundex space sqrt st_astext st_area st_contains st_distance "
                      "st_geometryfromtext st_x st_y str_to_date strcmp subdate substr substring "
                      "substring_index subtime sum sysdate system_user tan time time_format time_to_sec "
                      "timediff timestampadd timestampdiff to_base64 to_days to_seconds to_unixtime trim "
                      "truncate ucase uncompress uncompressed_length unhex unix_timestamp upper user utc_date "
                      "utc_time utc_timestamp uuid uuid_short uuid_to_bin values var_pop var_samp variance "
                      "version wait_for_executed_gtid_set weekday weekofyear weight_string year yearweek")
MYSQL_KW_SYSVARS = ("autocommit character_set_client character_set_connection character_set_database "
                    "character_set_results character_set_server collation_connection collation_server "
                    "completion_type foreign_key_checks group_concat_max_len have_innodb init_connect "
                    "interactive_timeout last_insert_id license lower_case_table_names max_allowed_packet "
                    "max_connections max_join_size max_user_connections sql_auto_is_null sql_big_selects "
                    "sql_buffer_result sql_log_bin sql_mode sql_notes sql_quote_show_create sql_safe_updates "
                    "sql_warnings storage_engine system_time_zone time_zone transaction_isolation "
                    "tx_isolation unique_checks version wait_timeout warning_count")
MYSQL_KW_PROC = ("asensitive before binary blob call case character condition contains continue cursor "
                 "declare deterministic do drop each elseif exit fetch float for found from grant group "
                 "handler if in inner inout insensitive int integer iterate join key leave left limit "
                 "loop open order out outer procedure reads ref returns rollback rollup schema select "
                 "sensitive specific sqlcode sqlstate sqlexception sqlwarning table then to undo union "
                 "until update usage using values view when where while with")
MYSQL_KW_USER1 = ("berkeleydb blackhole csv federated heap innodb memory merge myisam ndb performance_schema")
MYSQL_KW_USER2 = ("audit_admin binlog_admin connection_admin replication_applier replication_client "
                 "replication_slave set_user_id shutdown_admin super system_user")

# OScript keyword lists from the bundled Notepad++ `oscript` host language.
OSCRIPT_KW = ("break breakif by case continue continueif default downto else elseif end for goto if in "
              "repeat switch to until while function return void dll inbyref inout linked nodebug super "
              "this xcmd xfcn")
OSCRIPT_CONSTANTS = ("false true undefined booleantype bytestype datatype dynamictype errortype externtype "
                     "integertype listtype longtype objecttype objreftype pointtype realtype scripttype "
                     "stringtype undefinedtype voidtype")
OSCRIPT_OPERATORS = "and eq ge gt le lt ne not or xor"
OSCRIPT_TYPES = ("assoc boolean bytes date dynamic error extern file integer list long object point real "
                 "recarray record script string")
OSCRIPT_FUNCTIONS = ("datatypename echo echodebug echoerror echoinfo echostamp echowarn getfeatures "
                     "isdefined iserror isfeature isinvokable isnoterror isnotset isobject isset "
                     "isundefined length nparameters parameters pointh pointv type")
OSCRIPT_OBJECTS = ("cachetree capiconnect capierr capilog capilogin compiler dapisession dapinode "
                   "dapiversion dapistream filecopy fileprefs frame javaobject mailmessage pop3session "
                   "smtpsession ssloptions patfind patchange regex socket sqlconnection sqlcursor "
                   "uapisession uapiuser wapisession wapimap wapimaptask wapiwork")


# DataFlex keywords (crafted from the language reference; the lexer compares
# lower-cased identifiers against these lists, so all entries are lowercase).
DATAFLEX_KW = ("boolean break char date define delete false for forward integer move "
               "number repeat string true")
DATAFLEX_SCOPE_OPEN = ("begin begin_row begin_constraints begin_transaction cd_popup_object class "
                        "enum_list function item_list object procedure procedure_section struct "
                        "type while")
DATAFLEX_SCOPE_CLOSE = ("cd_end_object end end_class end_constraints end_enum_list end_function "
                        "end_item_list end_object end_procedure end_row end_struct end_transaction "
                        "end_type loop until")
DATAFLEX_OPERATORS = "+ - * / < > = ^ and iand ior lt gt eq ne not or"

# Progress / ABL keywords (primary list from the upstream
# test/examples/progress/SciTE.properties, block/task lists crafted from the
# lexer's classification rules).
ABL_KW = ("as define display end forward message name object progress run using "
          "variable visible")
ABL_KW_BLOCK_START = "do for each procedure function repeat"
ABL_KW_BLOCK_ANY = "if when on otherwise"
ABL_TASKMARKERS = "TODO FIXME"

# PowerPro keywords (crafted from the PowerPro script language).
POWERPRO_KW1 = "if else elseif for endif endfor local return"
POWERPRO_KW2 = "win debug exec"
POWERPRO_KW3 = "mouse keyboard clipboard"
POWERPRO_KW4 = "arg script text"

# Clarion keywords (crafted from the Clarion language; the case sensitive
# `clarion` lexer compares identifiers as written, the `clarionnocase`
# variant compares them upper-cased, so these lists are uppercase).
CLW_KW = "IF THEN ELSE END CASE OF RETURN LOOP WHILE DO UNTIL EXECUTE BREAK NEW"
CLW_COMPILER_DIRECTIVES = "COMPILE EQUATE INCLUDE OMIT"
CLW_BUILTIN_PROCS = "MESSAGE STOP BEEP CLIP"
CLW_RUNTIME_EXPRESSIONS = "TRUE FALSE NULL"
CLW_STRUCTS_DATATYPES = "MAP MODULE PROCEDURE CLASS QUEUE GROUP FILE RECORD WINDOW"
CLW_ATTRIBUTES = "BIND PROTECTED PRIVATE"
CLW_STANDARD_EQUATES = "EQU: OPT:"
CLW_RESERVED_LABELS = "APPLICATION CHAIN"

# Visual Prolog keywords (from the upstream
# test/examples/visualprolog/SciTE.properties).
VP_MAJOR_KW = ("goal namespace interface class implement open inherits supports resolve "
               "delegate monitor constants domains predicates constructors properties "
               "clauses facts string_lower atom_codes sort")
VP_MINOR_KW = ("any binary binaryNonAtomic boolean char compareResult factDB guard handle "
              "integer64 integerNative language null pointer real real32 stdcall string8 "
              "symbol apicall c thiscall prolog digits if then elseif else endif foreach "
              "do try catch finally erroneous failure procedure determ multi nondeterm "
              "anyflow and or externally from div mod rem quot in orelse otherwise "
              "unsigned unsigned64 unsignedNative")
VP_DIRECTIVE_KW = "include bininclude requires orrequires error message export externally options"
VP_DOC_KW = "short detail end exception withdomain"

# Dart keywords (from the upstream test/examples/dart/SciTE.properties).
DART_PRIMARY_KW = ("abstract as assert async await base break case catch class const "
                   "continue covariant default deferred do else enum export extends "
                   "extension external factory false final finally for get hide if "
                   "implements import in interface is late library mixin native new "
                   "null of on operator part required rethrow return sealed set show "
                   "static super switch sync this throw true try type typedef var when "
                   "while with yield")
DART_SECONDARY_KW = "Function Never bool double dynamic int num void"
DART_TERTIARY_KW = ("fBigInt Comparable Comparator Completer DateTime Deprecated Directory "
                    "DoubleLinkedQueue Duration Enum Error Exception Expando File FileLock "
                    "FileMode FileStat FileSystemEntity FileSystemEvent Future FutureOr "
                    "HashMap HashSet IOException Invocation Iterable IterableBase "
                    "IterableMixin Iterator LinkedHashMap LinkedHashSet LinkedList "
                    "LinkedListEntry List ListBase ListMixin ListQueue Map MapBase MapEntry "
                    "MapMixin MapView Match Null OSError Object Pattern Platform Point "
                    "Process Queue Random RawSocket RawSocketEvent Record Rectangle RegExp "
                    "RegExpMatch RuneIterator Runes ServerSocket Set SetBase SetMixin Sink "
                    "Socket SocketException SplayTreeMap SplayTreeSet StackTrace Stopwatch "
                    "Stream String StringBuffer StringSink Symbol SystemHash Timer Type Uri "
                    "UriData WeakReference")
DART_TYPES_KW = "Spacecraft Widget Container BuildContext"

# Modula-2/3 keywords (from the upstream test/examples/modula/SciTE.properties).
MODULA_KEYWORDS = ("AND ANY ARRAY AS BEGIN BITS BRANDED BY CASE CONST DIV DO ELSE ELSIF "
                   "END EVAL EXCEPT EXCEPTION EXIT EXPORTS FINALLY FOR FROM GENERIC IF "
                   "IMPORT IN INTERFACE LOCK LOOP METHODS MOD MODULE NOT OBJECT OF OR "
                   "OVERRIDES PROCEDURE RAISE RAISES READONLY RECORD REF REPEAT RETURN "
                   "REVEAL ROOT SET THEN TO TRY TYPE TYPECASE UNSAFE UNTIL UNTRACED VALUE "
                   "VAR WHILE WITH")
MODULA_RESERVED = ("ABS ADDRESS ADR ADRSIZE BITSIZE BOOLEAN BYTESIZE CARDINAL CEILING CHAR "
                   "DEC DISPOSE EXTENDED FALSE FIRST FLOAT FLOOR INC INTEGER ISTYPE LAST "
                   "LONGINT LONGREAL LOOPHOLE MAX MIN MUTEX NARROW NEW NIL NULL NUMBER ORD "
                   "REAL REFANY ROUND SUBARRAY TEXT TRUE TRUNC TYPECODE VAL WIDECHAR")
MODULA_OPERATORS = ("+ < # = ; .. : - > { } | := <: * <= ( ) ^ , => / >= [ ] . &")
MODULA_PRAGMA_KEYS = "EXTERNAL INLINE ASSERT TRACE FATAL UNUSED OBSOLETE NOWARN LINE PRAGMA"
MODULA_ESCAPE_CODES = "f n r t \\ \" '"
MODULA_DOXYGENE_KEYS = "author authors file brief date proc param result"

# F# keywords (from the upstream test/examples/fsharp/SciTE.properties).
FS_KEYWORDS = ("async task backgroundTask abstract and as assert base begin class default "
               "delegate do done downcast downto elif else end exception extern false "
               "finally fixed for fun function global if in inherit inline interface "
               "internal lazy let let! match match! member module mutable namespace new "
               "null of open or override private public rec return return! select static "
               "struct then to true try type upcast use use! val void when while with "
               "yield yield! atomic break checked component const constraint constructor "
               "continue eager event external fixed functor global include method mixin "
               "object parallel process protected pure sealed tailcall trait virtual "
               "volatile")
FS_FUNCTIONS = ("asr land lor lsl lsr lxor mod sig abs acos add allPairs append asin atan "
                "atan2 average averageBy base1 base2 blit cache cast ceil choose "
                "chunkBySize collect compareWith concat contains containsKey copy cos cosh "
                "count countBy create createBased delay difference distinct distinctBy "
                "empty eprintf except exists exists2 exactlyOne failwith fill filter find "
                "findBack findIndex findIndexBack findKey floor fold fold2 foldBack "
                "foldBack2 forall forall2 fprintf fst get groupBy head ignore indexed init "
                "initBased initInfinite intersect intersectMany invalidArg isEmpty "
                "isProperSubset isProperSuperset isSubset isSuperset item iter iter2 iteri "
                "iteri2 last length map map2 map3 mapFold mapFoldBack mapi mapi2 max maxBy "
                "maxElement min minBy minElement nameof not ofArray ofList ofSeq pairwise "
                "partition permute pick pown printf printfn raise readonly rebase reduce "
                "reduceBack remove replicate rev round scan scanBack seq set sin sinh "
                "singleton skip skipWhile snd sort sortBy sortByDescending sortDescending "
                "sortInPlace sortInPlaceBy sortInPlaceWith sortWith splitAt splitInto "
                "sprintf sqrt sub sum sumBy tail take takeWhile tan tanh toArray toList "
                "toSeq transpose truncate tryExactlyOne tryFind tryFindBack tryFindIndex "
                "tryFindIndexBack tryHead tryItem tryFindKey tryLast tryPick typeof unfold "
                "union unionMany unzip unzip3 where windowed zeroCreate zeroCreateBased zip "
                "zip3")
FS_TYPES = ("ArgumentException Array Array2D Array3D Array4D BigInteger Boolean Byte Char "
            "Collections Core CultureInfo DateTime Decimal Double Environment Expr Float "
            "FSharp Globalization Int16 Int32 Int64 IntPtr IO Linq List Map Math Microsoft "
            "NumberStyles Object Parallel Printf Random ResizeArray SByte Seq Set Single "
            "String System UInt16 UInt32 UInt64 UIntPtr array bigint bool byte byref char "
            "comparison decimal double enum equality Error Exception exn float float32 "
            "inref int int8 int16 int32 int64 list nativeint nativeptr None obj Ok option "
            "Option outref ref Result sbyte Some single string unmanaged unativeint uint "
            "uint8 uint16 uint32 uint64 unit void voidptr voption")

# GDScript keywords (from the Notepad++ langs.model.xml "gdscript" language).
GD_KW = ("if elif else for while match break continue pass return class class_name "
         "extends is in as self signal func const enum var breakpoint preload await "
         "yield assert void PI TAU INF NAN")
GD_HIGHLIGHT_KW = (
    "Color8 ColorN abs acos asin assert atan atan2 bytes2var cartesian2polar "
    "ceil char clamp convert cos cosh db2linear decimals dectime deep_equal "
    "deg2rad dict2inst ease exp floor fmod fposmod funcref get_stack hash "
    "inst2dict instance_from_id inverse_lerp is_equal_approx is_inf is_instance_valid is_nan is_zero_approx len lerp "
    "lerp_angle linear2db load log max min move_toward nearest_po2 ord parse_json "
    "polar2cartesian posmod pow preload print print_debug print_stack printerr printraw prints "
    "printt push_error push_warning rad2deg rand_range rand_seed randf randi randomize range "
    "range_lerp round seed sign sin sinh smoothstep sqrt step_decimals stepify "
    "str str2var tan tanh to_json type_exists typeof validate_json var2bytes var2str "
    "weakref wrapf wrapi yield AudioServer CameraServer ClassDB DisplayServer Engine EngineDebugger "
    "GDExtensionManager Geometry2D Geometry3D GodotSharp IP Input InputMap JavaClassWrapper JavaScriptBridge Marshalls "
    "NavigationMeshGenerator NavigationServer2D NavigationServer3D OS Performance PhysicsServer2D PhysicsServer2DManager PhysicsServer3D PhysicsServer3DManager ProjectSettings "
    "RenderingServer ResourceLoader ResourceSaver ResourceUID TextServerManager ThemeDB Time TranslationServer WorkerThreadPool XRServer "
    "AABB AcceptDialog AESContext AnimatedSprite AnimatedSprite3D AnimatedTexture Animation AnimationNode AnimationNodeAdd2 AnimationNodeAdd3 "
    "AnimationNodeAnimation AnimationNodeBlend2 AnimationNodeBlend3 AnimationNodeBlendSpace1D AnimationNodeBlendSpace2D AnimationNodeBlendTree AnimationNodeOneShot AnimationNodeOutput AnimationNodeStateMachine AnimationNodeStateMachinePlayback "
    "AnimationNodeStateMachineTransition AnimationNodeTimeScale AnimationNodeTimeSeek AnimationNodeTransition AnimationPlayer AnimationRootNode AnimationTrackEditPlugin AnimationTree AnimationTreePlayer Area "
    "Area2D Array ArrayMesh ARVRAnchor ARVRCamera ARVRController ARVRInterface ARVRInterfaceGDNative ARVROrigin ARVRPositionalTracker "
    "ARVRServer AspectRatioContainer AStar AStar2D AtlasTexture AudioBusLayout AudioEffect AudioEffectAmplify AudioEffectBandLimitFilter AudioEffectBandPassFilter "
    "AudioEffectCapture AudioEffectChorus AudioEffectCompressor AudioEffectDelay AudioEffectDistortion AudioEffectEQ AudioEffectEQ10 AudioEffectEQ21 AudioEffectEQ6 AudioEffectFilter "
    "AudioEffectHighPassFilter AudioEffectHighShelfFilter AudioEffectInstance AudioEffectLimiter AudioEffectLowPassFilter AudioEffectLowShelfFilter AudioEffectNotchFilter AudioEffectPanner AudioEffectPhaser AudioEffectPitchShift "
    "AudioEffectRecord AudioEffectReverb AudioEffectSpectrumAnalyzer AudioEffectSpectrumAnalyzerInstance AudioEffectStereoEnhance AudioServer AudioStream AudioStreamGenerator AudioStreamGeneratorPlayback AudioStreamMicrophone "
    "AudioStreamMP3 AudioStreamOGGVorbis AudioStreamPlayback AudioStreamPlaybackResampled AudioStreamPlayer AudioStreamPlayer2D AudioStreamPlayer3D AudioStreamRandomPitch AudioStreamSample BackBufferCopy "
    "BakedLightmap BakedLightmapData BaseButton Basis BitMap BitmapFont Bone2D BoneAttachment bool BoxContainer "
    "BoxShape Button ButtonGroup CallbackTweener Camera Camera2D CameraFeed CameraServer CameraTexture CanvasItem "
    "CanvasItemMaterial CanvasLayer CanvasModulate CapsuleMesh CapsuleShape CapsuleShape2D CenterContainer CharFXTransform CheckBox CheckButton "
    "CircleShape2D ClassDB ClippedCamera CollisionObject CollisionObject2D CollisionPolygon CollisionPolygon2D CollisionShape CollisionShape2D Color "
    "ColorPicker ColorPickerButton ColorRect ConcavePolygonShape ConcavePolygonShape2D ConeTwistJoint ConfigFile ConfirmationDialog Container Control "
    "ConvexPolygonShape ConvexPolygonShape2D CPUParticles CPUParticles2D Crypto CryptoKey CSGBox CSGCombiner CSGCylinder CSGMesh "
    "CSGPolygon CSGPrimitive CSGShape CSGSphere CSGTorus CSharpScript CubeMap CubeMesh CullInstance Curve "
    "Curve2D Curve3D CurveTexture CylinderMesh CylinderShape DampedSpringJoint2D Dictionary DirectionalLight Directory DTLSServer "
    "DynamicFont DynamicFontData EditorExportPlugin EditorFeatureProfile EditorFileDialog EditorFileSystem EditorFileSystemDirectory EditorImportPlugin EditorInspector EditorInspectorPlugin "
    "EditorInterface EditorPlugin EditorProperty EditorResourceConversionPlugin EditorResourcePicker EditorResourcePreview EditorResourcePreviewGenerator EditorSceneImporter EditorSceneImporterFBX EditorSceneImporterGLTF "
    "EditorScenePostImport EditorScript EditorScriptPicker EditorSelection EditorSettings EditorSpatialGizmo EditorSpatialGizmoPlugin EditorSpinSlider EditorVCSInterface EncodedObjectAsID "
    "Engine Environment Expression ExternalTexture File FileDialog FileSystemDock float FlowContainer Font "
    "FuncRef GDNative GDNativeLibrary GDScript GDScriptFunctionState Generic6DOFJoint Geometry GeometryInstance GIProbe GIProbeData "
    "GLTFAccessor GLTFAnimation GLTFBufferView GLTFCamera GLTFDocument GLTFLight GLTFMesh GLTFNode GLTFSkeleton GLTFSkin "
    "GLTFSpecGloss GLTFState GLTFTexture GodotSharp Gradient GradientTexture GradientTexture2D GraphEdit GraphNode GridContainer "
    "GridMap GrooveJoint2D HashingContext HBoxContainer HeightMapShape HFlowContainer HingeJoint HMACContext HScrollBar HSeparator "
    "HSlider HSplitContainer HTTPClient HTTPRequest Image ImageTexture ImmediateGeometry Input InputEvent InputEventAction "
    "InputEventGesture InputEventJoypadButton InputEventJoypadMotion InputEventKey InputEventMagnifyGesture InputEventMIDI InputEventMouse InputEventMouseButton InputEventMouseMotion InputEventPanGesture "
    "InputEventScreenDrag InputEventScreenTouch InputEventWithModifiers InputMap InstancePlaceholder int InterpolatedCamera IntervalTweener IP ItemList "
    "JavaClass JavaClassWrapper JavaScript JavaScriptObject JNISingleton Joint Joint2D JSON JSONParseResult JSONRPC "
    "KinematicBody KinematicBody2D KinematicCollision KinematicCollision2D Label Label3D LargeTexture Light Light2D LightOccluder2D "
    "Line2D LineEdit LineShape2D LinkButton Listener Listener2D MainLoop MarginContainer Marshalls Material "
    "MenuButton Mesh MeshDataTool MeshInstance MeshInstance2D MeshLibrary MeshTexture MethodTweener MobileVRInterface MultiMesh "
    "MultiMeshInstance MultiMeshInstance2D MultiplayerAPI MultiplayerPeerGDNative Mutex NativeScript Navigation Navigation2D Navigation2DServer NavigationAgent "
    "NavigationAgent2D NavigationMesh NavigationMeshGenerator NavigationMeshInstance NavigationObstacle NavigationObstacle2D NavigationPolygon NavigationPolygonInstance NavigationServer NetworkedMultiplayerCustom "
    "NetworkedMultiplayerENet NetworkedMultiplayerPeer NinePatchRect Node Node2D NodePath NoiseTexture Object Occluder OccluderPolygon2D "
    "OccluderShape OccluderShapePolygon OccluderShapeSphere OmniLight OpenSimplexNoise OptionButton OS PackedDataContainer PackedDataContainerRef PackedScene "
    "PackedSceneGLTF PacketPeer PacketPeerDTLS PacketPeerGDNative PacketPeerStream PacketPeerUDP Panel PanelContainer PanoramaSky ParallaxBackground "
    "ParallaxLayer Particles Particles2D ParticlesMaterial Path Path2D PathFollow PathFollow2D PCKPacker Performance "
    "PHashTranslation PhysicalBone Physics2DDirectBodyState Physics2DDirectSpaceState Physics2DServer Physics2DShapeQueryParameters Physics2DTestMotionResult PhysicsBody PhysicsBody2D PhysicsDirectBodyState "
    "PhysicsDirectSpaceState PhysicsMaterial PhysicsServer PhysicsShapeQueryParameters PhysicsTestMotionResult PinJoint PinJoint2D Plane PlaneMesh PlaneShape "
    "PluginScript PointMesh Polygon2D PolygonPathFinder PoolByteArray PoolColorArray PoolIntArray PoolRealArray PoolStringArray PoolVector2Array "
    "PoolVector3Array Popup PopupDialog PopupMenu PopupPanel Portal Position2D Position3D PrimitiveMesh PrismMesh "
    "ProceduralSky ProgressBar ProjectSettings PropertyTweener ProximityGroup ProxyTexture QuadMesh Quat RandomNumberGenerator Range "
    "RayCast RayCast2D RayShape RayShape2D Rect2 RectangleShape2D Reference ReferenceRect ReflectionProbe RegEx "
    "RegExMatch RemoteTransform RemoteTransform2D Resource ResourceFormatLoader ResourceFormatSaver ResourceImporter ResourceInteractiveLoader ResourceLoader ResourcePreloader "
    "ResourceSaver RichTextEffect RichTextLabel RID RigidBody RigidBody2D Room RoomGroup RoomManager RootMotionView "
    "SceneState SceneTree SceneTreeTimer SceneTreeTween Script ScriptCreateDialog ScriptEditor ScrollBar ScrollContainer SegmentShape2D "
    "Semaphore Separator Shader ShaderMaterial Shape Shape2D ShapeCast ShapeCast2D ShortCut Skeleton "
    "Skeleton2D SkeletonIK Skin SkinReference Sky Slider SliderJoint SoftBody Spatial SpatialGizmo "
    "SpatialMaterial SpatialVelocityTracker SphereMesh SphereShape SpinBox SplitContainer SpotLight SpringArm Sprite Sprite3D "
    "SpriteBase3D SpriteFrames StaticBody StaticBody2D StreamPeer StreamPeerBuffer StreamPeerGDNative StreamPeerSSL StreamPeerTCP StreamTexture "
    "String StyleBox StyleBoxEmpty StyleBoxFlat StyleBoxLine StyleBoxTexture SurfaceTool TabContainer Tabs TCP_Server "
    "TextEdit TextFile TextMesh Texture Texture3D TextureArray TextureButton TextureLayered TextureProgress TextureRect "
    "Theme Thread TileMap TileSet Time Timer ToolButton TorusMesh TouchScreenButton Transform "
    "Transform2D Translation TranslationServer Tree TreeItem TriangleMesh Tween Tweener UDPServer UndoRedo "
    "UPNP UPNPDevice Variant VBoxContainer Vector2 Vector3 VehicleBody VehicleWheel VFlowContainer VideoPlayer "
    "VideoStream VideoStreamGDNative VideoStreamTheora VideoStreamWebm Viewport ViewportContainer ViewportTexture VisibilityEnabler VisibilityEnabler2D VisibilityNotifier "
    "VisibilityNotifier2D VisualInstance VisualScript VisualScriptBasicTypeConstant VisualScriptBuiltinFunc VisualScriptClassConstant VisualScriptComment VisualScriptComposeArray VisualScriptCondition VisualScriptConstant "
    "VisualScriptConstructor VisualScriptCustomNode VisualScriptDeconstruct VisualScriptEditor VisualScriptEmitSignal VisualScriptEngineSingleton VisualScriptExpression VisualScriptFunction VisualScriptFunctionCall VisualScriptFunctionState "
    "VisualScriptGlobalConstant VisualScriptIndexGet VisualScriptIndexSet VisualScriptInputAction VisualScriptIterator VisualScriptLists VisualScriptLocalVar VisualScriptLocalVarSet VisualScriptMathConstant VisualScriptNode "
    "VisualScriptOperator VisualScriptPreload VisualScriptPropertyGet VisualScriptPropertySet VisualScriptResourcePath VisualScriptReturn VisualScriptSceneNode VisualScriptSceneTree VisualScriptSelect VisualScriptSelf "
    "VisualScriptSequence VisualScriptSubCall VisualScriptSwitch VisualScriptTypeCast VisualScriptVariableGet VisualScriptVariableSet VisualScriptWhile VisualScriptYield VisualScriptYieldSignal VisualServer "
    "VisualShader VisualShaderNode VisualShaderNodeBooleanConstant VisualShaderNodeBooleanUniform VisualShaderNodeColorConstant VisualShaderNodeColorFunc VisualShaderNodeColorOp VisualShaderNodeColorUniform VisualShaderNodeCompare VisualShaderNodeCubeMap "
    "VisualShaderNodeCubeMapUniform VisualShaderNodeCustom VisualShaderNodeDeterminant VisualShaderNodeDotProduct VisualShaderNodeExpression VisualShaderNodeFaceForward VisualShaderNodeFresnel VisualShaderNodeGlobalExpression VisualShaderNodeGroupBase VisualShaderNodeIf "
    "VisualShaderNodeInput VisualShaderNodeIs VisualShaderNodeOuterProduct VisualShaderNodeOutput VisualShaderNodeScalarClamp VisualShaderNodeScalarConstant VisualShaderNodeScalarDerivativeFunc VisualShaderNodeScalarFunc VisualShaderNodeScalarInterp VisualShaderNodeScalarOp "
    "VisualShaderNodeScalarSmoothStep VisualShaderNodeScalarSwitch VisualShaderNodeScalarUniform VisualShaderNodeSwitch VisualShaderNodeTexture VisualShaderNodeTextureUniform VisualShaderNodeTextureUniformTriplanar VisualShaderNodeTransformCompose VisualShaderNodeTransformConstant VisualShaderNodeTransformDecompose "
    "VisualShaderNodeTransformFunc VisualShaderNodeTransformMult VisualShaderNodeTransformUniform VisualShaderNodeTransformVecMult VisualShaderNodeUniform VisualShaderNodeUniformRef VisualShaderNodeVec3Constant VisualShaderNodeVec3Uniform VisualShaderNodeVectorClamp VisualShaderNodeVectorCompose "
    "VisualShaderNodeVectorDecompose VisualShaderNodeVectorDerivativeFunc VisualShaderNodeVectorDistance VisualShaderNodeVectorFunc VisualShaderNodeVectorInterp VisualShaderNodeVectorLen VisualShaderNodeVectorOp VisualShaderNodeVectorRefract VisualShaderNodeVectorScalarMix VisualShaderNodeVectorScalarSmoothStep "
    "VisualShaderNodeVectorScalarStep VisualShaderNodeVectorSmoothStep VScrollBar VSeparator VSlider VSplitContainer WeakRef WebRTCDataChannel WebRTCDataChannelGDNative WebRTCMultiplayer "
    "WebRTCPeerConnection WebRTCPeerConnectionGDNative WebSocketClient WebSocketMultiplayerPeer WebSocketPeer WebSocketServer WebXRInterface WindowDialog World World2D "
    "WorldEnvironment X509Certificate XMLParser YSort"
)
# Nim keywords (from the Notepad++ langs.model.xml "nim" language; the legacy
# nimrod lexer shares them, its scanIdent lower-cases and strips '_').
NIM_KW = ("addr and as asm bind block break case cast concept const continue "
          "converter defer discard distinct div do elif else end enum except "
          "export finally for from func if import in include interface is isnot "
          "iterator let macro method mixin mod nil not notin object of or out "
          "proc ptr raise ref return shl shr static template try tuple type "
          "using var when while xor yield")

# TADS3 keywords (the language's reserved words; the lexer ships no default
# lists, user lists mirror the "User defined 1..3" slots; "thing" appears in
# both user lists to pin the user2-before-user1 precedence).
TADS3_KW = ("and break case catch class continue default delete do else enum "
            "finally for function goto if in is local method new nil not "
            "object operator or property return self switch template throw "
            "try while")
TADS3_USER1 = "thing item room actor"
TADS3_USER2 = "thing dobj iobj"
TADS3_USER3 = "silverKey brassLamp"

# Troff keyword lists from the upstream test/examples/troff/SciTE.properties.
TROFF_REQUESTS = ("ab ad af aln als am am1 ami ami1 as as1 asciify "
                 "backtrace bd blm box boxa bp br brp break "
                 "c2 cc ce cf cflags ch char chop class close color composite continue cp cs cu "
                 "da de de1 defcolor dei dei1 device devicem di do ds ds1 dt "
                 "ec ecr ecs el em eo ev evc ex "
                 "fam fc fchar fcolor fi fl fp fschar fspecial ft ftr fzoom "
                 "gcolor "
                 "hc hcode hla hlm hpf hpfa hpfcode hw hy hym hys "
                 "ie if ig . in it itc "
                 "kern "
                 "lc length linetabs linetabs lf lg ll lsm ls lt "
                 "mc mk mso "
                 "na ne nf nh nm nn nop nr nroff ns nx "
                 "open opena os output "
                 "pc pev pi pl pm pn pnr po ps psbb pso ptr pvs pvs "
                 "rchar rd return rfschar rj rm rn rnn rr rs rt "
                 "schar shc shift sizes so sp special spreadwarn ss sty substring sv sy "
                 "ta tc ti tkf tl tm tm1 tmc tr trf trin trnt troff "
                 "uf ul unformat "
                 "vpt vs "
                 "warn warnscale wh while write writec writem")
TROFF_FLOW_COND = "if ie while"
TROFF_FLOW_NOCOND = "el nop"
TROFF_IGNORE_BLOCKS = "ig"
TROFF_ENDMAC_BLOCKS = "am am1 de de1"


# AutoIt3 host keywords (crafted; the lexer uses eight keyword slots).
AU3_KW = "continuecase continueloop default dim do until enum exit exitloop for next func endfunc global if else elseif endif local redim return select case endselect static step switch endswitch then to wend while with endwith"
AU3_FUNC = "abs acos adlibregister ascii atan bitand bitnot bitor bitshift call ceil chr clipget clipput"
AU3_MACRO = "@error @extended @scriptdir @cr @crlf @tab @desktopdir @username @autoitversion"
AU3_SENTKEYS = "{enter} {esc} {tab} {f5} {up} {down} {space} {bs}"
AU3_PP = "#include #include-once #region #endregion #forceref #pragma"
AU3_SPECIAL = "true false and or not"
AU3_EXPAND = "stdoutread stderrread"
AU3_UDF = "_arrayadd _guictrlcreateedit _ispressed"

# Baan 3GL/4GL keywords (crafted; the lexer uses nine slots, the ninth
# stays unset in fixtures — both implementations see identical input).
BAAN_KW = "as at base based before begin between boolean break by call case check clear const continue declare default double else empty end endcase endfor endforloop endif endwhile enum exit export extern fixed for from function goto global if import in include long on other package pointer print ref repeat return select set shared skip static step stop string subcase then throw to transaction until void when where while"
BAAN_STD = "abort.io attribute.code attr.code$ bms.add"
BAAN_ABRIDGED = "seq.open* chart* abort*"
BAAN_MAIN_SEC = "before.program functions form main.menu.table selection.section"
BAAN_SUB_SEC = "after.form before.form init.form on.input"
BAAN_PREDEF = "e.* fg.* tty.*"
BAAN_ATTR = "title text"
BAAN_ENUMS = "enum.field"

# Haskell keywords: Notepad++ langs.model.xml instre1 (extended with
# "foreign", which the lexer's FFI mode tracks); the FFI and reserved
# operator lists follow the Haskell FFI spec / GHC reserved operators.
# HASKELL_KW_MIN omits qualified/as/hiding so the contextual keyword-mode
# branches of the lexer (import-2/3 transitions, module styling after
# qualified) are exercised too — with those words in list 0 the lexer's
# word-list branch wins and the mode resets to default instead.
HASKELL_KW = "as case class data default deriving do else foreign hiding if import in infix infixl infixr instance let module newtype of proc qualified rec then type where _"
HASKELL_KW_MIN = "case data default deriving do else foreign if import in infix infixl infixr instance let module newtype of then type where"
HASKELL_FFI = "import export ccall safe unsafe interruptible stdcall javascript prim"
HASKELL_RESERVED_OPS = ".. :: = \\ | <- -> @ ~ =>"

# Julia keywords: upstream test/examples/julia/SciTE.properties (the bundled
# Notepad++ langs.model.xml has no julia entry).
JULIA_KW = "const end for function in where"
JULIA_TYPES = "Int Number"
JULIA_CONSTANTS = "true"
JULIA_FUNCS = "println"


# Raku keywords: upstream test/examples/raku/SciTE.properties
# (slots 1-7 of the reference configuration; N++ langs.model.xml only
# carries the first two of these lists).
RAKU_KW = (
    "BEGIN CATCH CHECK CONTROL END ENTER EVAL FIRST INIT KEEP LAST LEAVE NEXT "
    "POST PRE START TEMP UNDO after also andthen as async augment bag before but "
    "category circumfix class cmp complex constant contend default defer div does "
    "dynamic else elsif enum eq eqv extra fail fatal ff fff for gather gcd ge "
    "given grammar gt handles has if infix is lcm le leave leg let lift loop lt "
    "macro make maybe method mix mod module multi ne not o only oo or orelse "
    "orwith postcircumfix postfix prefix proto regex repeat require return-rw "
    "returns role rule size_t slang start str submethod subset supersede take "
    "temp term token trusts try unit unless until when where while with without x "
    "xor xx "
)

RAKU_FUNCTIONS = (
    "ACCEPTS AT-KEY EVALFILE EXISTS-KEY Filetests IO STORE abs accept acos acosec "
    "acosech acosh acotan acotanh alarm and antipairs asec asech asin asinh atan "
    "atan2 atanh base bind binmode bless break caller ceiling chars chdir chmod "
    "chomp chop chr chroot chrs cis close closedir codes comb conj connect "
    "contains continue cos cosec cosech cosh cotan cotanh crypt dbm defined die "
    "do dump each elems eof exec exists exit exp expmod fc fcntl fileno flat flip "
    "flock floor fmt fork formats functions get getc getpeername getpgrp getppid "
    "getpriority getsock gist glob gmtime goto grep hyper import index int invert "
    "ioctl is-prime iterator join keyof keys kill kv last lazy lc lcfirst lines "
    "link list listen local localtime lock log log10 lsb lstat map match mkdir "
    "msb msg my narrow new next no of open ord ords our pack package pairs path "
    "pick pipe polymod pop pos pred print printf prototype push quoting race rand "
    "read readdir readline readlink readpipe recv redo ref rename requires reset "
    "return reverse rewinddir rindex rmdir roots round samecase say scalar sec "
    "sech seek seekdir select semctl semget semop send set setpgrp setpriority "
    "setsockopt shift shm shutdown sign sin sinh sleep sockets sort splice split "
    "sprintf sqrt srand stat state study sub subst substr substr-rw succ symlink "
    "sys syscall system syswrite tan tanh tc tclc tell telldir tie time times "
    "trans trim trim-leading trim-trailing truncate uc ucfirst unimatch uniname "
    "uninames uniprop uniprops unival unlink unpack unpolar unshift untie use "
    "utime values wait waitpid wantarray warn wordcase words write "
)

RAKU_TYPES_BASIC = (
    "AST Any Block Bool CallFrame Callable Code Collation Compiler Complex "
    "ComplexStr Cool CurrentThreadScheduler Date DateTime Dateish Distribution "
    "Distribution::Hash Distribution::Locally Distribution::Path Duration "
    "Encoding Encoding::Registry Endian FatRat ForeignCode HyperSeq HyperWhatever "
    "Instant Int IntStr Junction Label Lock::Async Macro Method Mu Nil Num NumStr "
    "Numeric ObjAt Parameter Perl PredictiveIterator Proxy RaceSeq Rat RatStr "
    "Rational Real Routine Routine::WrapHandle Scalar Sequence Signature Str "
    "StrDistance Stringy Sub Submethod Telemetry Telemetry::Instrument::Thread "
    "Telemetry::Instrument::ThreadPool Telemetry::Instrument::Usage "
    "Telemetry::Period Telemetry::Sampler UInt ValueObjAt Variable Version "
    "Whatever WhateverCode atomicint bit bool buf buf1 buf16 buf2 buf32 buf4 "
    "buf64 buf8 int int1 int16 int2 int32 int4 int64 int8 long longlong num num32 "
    "num64 rat rat1 rat16 rat2 rat32 rat4 rat64 rat8 uint uint1 uint16 uint2 "
    "uint32 uint4 uint64 uint8 utf16 utf32 utf8 "
)

RAKU_TYPES_COMPOSITE = (
    "Array Associative Bag BagHash Baggy Blob Buf Capture Enumeration Hash "
    "Iterable Iterator List Map Mix MixHash Mixy NFC NFD NFKC NFKD Pair "
    "Positional PositionalBindFailover PseudoStash QuantHash Range Seq Set "
    "SetHash Setty Slip Stash Uni utf8 "
)

RAKU_TYPES_DOMAIN = (
    "Attribute Cancellation Channel CompUnit CompUnit::Repository "
    "CompUnit::Repository::FileSystem CompUnit::Repository::Installation Distro "
    "Grammar IO IO::ArgFiles IO::CatHandle IO::Handle IO::Notification IO::Path "
    "IO::Path::Cygwin IO::Path::QNX IO::Path::Unix IO::Path::Win32 IO::Pipe "
    "IO::Socket IO::Socket::Async IO::Socket::INET IO::Spec IO::Spec::Cygwin "
    "IO::Spec::QNX IO::Spec::Unix IO::Spec::Win32 IO::Special Kernel Lock Match "
    "Order Pod::Block Pod::Block::Code Pod::Block::Comment Pod::Block::Declarator "
    "Pod::Block::Named Pod::Block::Para Pod::Block::Table Pod::Defn "
    "Pod::FormattingCode Pod::Heading Pod::Item Proc Proc::Async Promise Regex "
    "Scheduler Semaphore Supplier Supplier::Preserving Supply Systemic Tap Thread "
    "ThreadPoolScheduler VM "
)

RAKU_TYPES_EXCEPTIONS = (
    "Backtrace Backtrace::Frame CX::Done CX::Emit CX::Last CX::Next CX::Proceed "
    "CX::Redo CX::Return CX::Succeed CX::Take CX::Warn Exception Failure X::AdHoc "
    "X::Anon::Augment X::Anon::Multi X::Assignment::RO X::Attribute::NoPackage "
    "X::Attribute::Package X::Attribute::Required X::Attribute::Undeclared "
    "X::Augment::NoSuchType X::Bind X::Bind::NativeType X::Bind::Slice "
    "X::Caller::NotDynamic X::Channel::ReceiveOnClosed X::Channel::SendOnClosed "
    "X::Comp X::Composition::NotComposable X::Constructor::Positional X::Control "
    "X::ControlFlow X::ControlFlow::Return X::DateTime::TimezoneClash "
    "X::Declaration::Scope X::Declaration::Scope::Multi X::Does::TypeObject "
    "X::Dynamic::NotFound X::Eval::NoSuchLang X::Export::NameClash X::IO "
    "X::IO::Chdir X::IO::Chmod X::IO::Copy X::IO::Cwd X::IO::Dir "
    "X::IO::DoesNotExist X::IO::Link X::IO::Mkdir X::IO::Move X::IO::Rename "
    "X::IO::Rmdir X::IO::Symlink X::IO::Unlink X::Inheritance::NotComposed "
    "X::Inheritance::Unsupported X::Method::InvalidQualifier X::Method::NotFound "
    "X::Method::Private::Permission X::Method::Private::Unqualified "
    "X::Mixin::NotComposable X::NYI X::NoDispatcher X::Numeric::Real X::OS "
    "X::Obsolete X::OutOfRange X::Package::Stubbed X::Parameter::Default "
    "X::Parameter::MultipleTypeConstraints X::Parameter::Placeholder "
    "X::Parameter::Twigil X::Parameter::WrongOrder X::Phaser::Multiple "
    "X::Phaser::PrePost X::Placeholder::Block X::Placeholder::Mainline X::Pod "
    "X::Proc::Async X::Proc::Async::AlreadyStarted X::Proc::Async::BindOrUse "
    "X::Proc::Async::CharsOrBytes X::Proc::Async::MustBeStarted "
    "X::Proc::Async::OpenForWriting X::Proc::Async::TapBeforeSpawn "
    "X::Proc::Unsuccessful X::Promise::CauseOnlyValidOnBroken X::Promise::Vowed "
    "X::Redeclaration X::Role::Initialization X::Scheduler::CueInNaNSeconds "
    "X::Seq::Consumed X::Sequence::Deduction X::Signature::NameClash "
    "X::Signature::Placeholder X::Str::Numeric X::StubCode X::Syntax "
    "X::Syntax::Augment::WithoutMonkeyTyping X::Syntax::Comment::Embedded "
    "X::Syntax::Confused X::Syntax::InfixInTermPosition X::Syntax::Malformed "
    "X::Syntax::Missing X::Syntax::NegatedPair X::Syntax::NoSelf "
    "X::Syntax::Number::RadixOutOfRange X::Syntax::P5 X::Syntax::Perl5Var "
    "X::Syntax::Regex::Adverb X::Syntax::Regex::SolitaryQuantifier "
    "X::Syntax::Reserved X::Syntax::Self::WithoutObject "
    "X::Syntax::Signature::InvocantMarker X::Syntax::Term::MissingInitializer "
    "X::Syntax::UnlessElse X::Syntax::Variable::Match "
    "X::Syntax::Variable::Numeric X::Syntax::Variable::Twigil X::Temporal "
    "X::Temporal::InvalidFormat X::TypeCheck X::TypeCheck::Assignment "
    "X::TypeCheck::Binding X::TypeCheck::Return X::TypeCheck::Splice "
    "X::Undeclared "
)

RAKU_ADVERBS = (
    "D a array b backslash c closure delete double exec exists f function h hash "
    "heredoc k kv p q qq quotewords s scalar single sym to v val w words ww x "
)


FIXTURES = [
    # (lexer, name, keywords0..3, props, text)
    ("cpp", "basic", ["int return void char if else", "-", "-", "-"], "-",
     b"int main() {\n\t// comment\n\treturn 0;\n}\n"),
    ("cpp", "keywords_and_classes",
     ["int return void class struct public private const",
      "NULL",
      "-", "std string vector"],
     "-",
     b"class Foo {\npublic:\n\tint value;\n};\n\nint main() {\n\tstd::string s;\n\tFoo f;\n\treturn 0;\n}\n"),
    ("cpp", "comments", ["-", "-", "-", "-"], "-",
     b"a // line comment\nb /* block */ c\n// TODO fix\n/** doc */\n/// doc line\n//! doc bang\n"
     b"/* multi\n   line\n   comment */\nint x;\n"),
    ("cpp", "doc_keywords",
     ["-", "-", "param return brief", "-"], "-",
     b"/** \\brief Does things.\n    \\param x the value.\n    \\return nothing.\n*/\nvoid f(int x);\n"),
    ("cpp", "preprocessor",
     ["if else endif define include", "-", "-", "-"],
     "-",
     b"#define VALUE 42\n#if VALUE\nint active;\n#else\nint inactive;\n#endif\n#include <string>\n#include \"local.h\"\n"
     b"#ifdef UNDEFINED_THING\nint hidden;\n#endif\nint visible;\n"),
    ("cpp", "preprocessor_expression",
     ["if else endif", "-", "-", "-"],
     "-",
     b"#if 1 + 2 == 3\nint yes;\n#else\nint no;\n#endif\n#if defined FOO\nint foo_yes;\n#endif\n"
     b"#if !defined BAR\nint bar_no;\n#endif\n"),
    ("cpp", "raw_strings", ["-", "-", "-", "-"], "-",
     b'const char *a = R"(plain)";\nconst char *b = R"deli(with (parens) inside)deli";\n'
     b'const char *c = R"()";\nconst char *d = "normal";\n'),
    ("cpp", "numbers", ["-", "-", "-", "-"], "-",
     b"int a = 42;\nint b = 0x1F;\nint c = 0b1010;\nfloat d = 3.14;\nfloat e = 1e10;\n"
     b"float f = 1.5e-3;\nint g = 1'000'000;\nlong h = 123456789L;\nint i = 0x'FF;\nfloat j = .5;\n"),
    ("cpp", "numbers_underscore_separator", ["-", "-", "-", "-"], "lexer.cpp.digit.separator=_",
     b"int a = 1_000_000;\nint b = 1'000;\nfloat c = 1_5.0;\n"),
    ("cpp", "strings", ["-", "-", "-", "-"], "-",
     b'char *s = "hello\\nworld";\nchar c = \'x\';\nchar e = \'\\\\\';\n'
     b'const char *u = u8"utf8";\nconst wchar_t *w = L"wide";\n'
     b'const char *unterminated = "oops\nint after;\n'),
    ("cpp", "escape_sequences", ["-", "-", "-", "-"], "lexer.cpp.escape.sequence=1",
     b'char *s = "a\\x41\\u0042\\U0001F600\\101\\tb\\nc";\nchar c = \'\\n\';\n'),
    ("cpp", "operators_and_regex", ["-", "-", "-", "-"], "-",
     b"a + b - c * d / e % f;\na == b; a != b; a <= b; a >= b;\n"
     b"if (x) { y(); } else { z(); }\n"
     b're.search("pattern[abc]*", text);\nvar re = /abc+d/gi;\n'),
    ("cpp", "user_literals", ["-", "-", "-", "-"], "-",
     b'auto t = 42s;\nauto x = 1_000u;\nauto f = 2.5f;\nauto str = "text"_; \n'),
    ("cpp", "verbatim_cs", ["-", "-", "-", "-"], "-",
     b'string p = @"C:\\path\\to";\nstring q = @"with ""quotes""";\nstring r = "normal";\n'),
    ("cpp", "hashquoted", ["-", "-", "-", "-"], "lexer.cpp.hashquoted.strings=1",
     b'string a = #"hash quoted";\nstring b = #"escaped \\" ok";\n'),
    ("cpp", "triplequoted", ["-", "-", "-", "-"], "lexer.cpp.triplequoted.strings=1",
     b'string a = """triple\nquoted\nstring""";\nstring b = "x";\n'),
    ("cpp", "backquoted_go", ["-", "-", "-", "-"], "lexer.cpp.backquoted.strings=1",
     b'var s = `raw\nstring`;\nvar t = "normal";\n'),
    ("cpp", "template_literal", ["-", "-", "-", "-"], "lexer.cpp.backquoted.strings=2",
     b'let s = `count ${value + 1} times`;\nlet t = `plain`;\n'),
    ("cpp", "uuid_idl", ["-", "-", "-", "-"], "-",
     b'uuid(8a637b0c-2ee6-11d4-8c4f-00c04fde9a26)\ninterface Foo { };\n'),
    ("cpp", "task_markers",
     ["-", "-", "-", "TODO FIXME NOTE"], "-",
     b"// TODO fix this\nint a; // NOTE and FIXME here\n/* TODO in block */\nint b;\n"),
    ("cpp", "folding_braces", ["int return void if else", "-", "-", "-"],
     "fold=1;fold.compact=1",
     b"int main() {\n\tif (x) {\n\t\ty();\n\t}\n\treturn 0;\n}\n\nvoid g() {\n\tz();\n}\n"),
    ("cpp", "folding_comments", ["-", "-", "-", "-"],
     "fold=1;fold.comment=1;fold.compact=1",
     b"/* header\n   comment\n*/\nint a;\n// {\nint b;\n// }\n{ }\n"),
    ("cpp", "folding_preprocessor", ["-", "-", "-", "-"],
     "fold=1;fold.preprocessor=1;fold.compact=1",
     b"#region part\nint a;\n#endregion\n#if 1\nint b;\n#endif\n"),
    ("cpp", "styling_within_preprocessor", ["include define", "-", "-", "-"],
     "styling.within.preprocessor=1",
     b"#include <string>\n#define VALUE 42\nint x;\n"),
    ("cpp", "inactive_styling", ["if else endif", "-", "-", "-"], "-",
     b"#if 0\nint dead;\n#else\nint alive;\n#endif\n"),
    ("cpp", "shebang", ["-", "-", "-", "-"], "-",
     b"#!/usr/bin/env node\nvar x = 1;\n"),
    ("cpp", "line_continuation", ["-", "-", "-", "-"], "-",
     b'#define LONG \\\n    multi \\\n    line\nint a;\nconst char *s = "cont\ninued";\nint c;\n'),
    ("cpp", "dollars_disabled", ["-", "-", "-", "-"], "lexer.cpp.allow.dollars=0",
     b"int $var = 1;\nint normal = 2;\n"),
    ("cpp", "cppnocase_basic", ["INT Return VOID", "-", "-", "-"], "-",
     b"int main() { INT x; RETURN 0; }\nint y = void_z;\n"),
    ("cpp", "no_case_keywords", ["int RETURN void", "-", "-", "-"], "-",
     b"int Foo() { RETURN 1; }\nRETURN 2;\n"),

    # --- JavaScript and TypeScript (served by the cpp lexer, keyword sets
    # from the bundled Notepad++ langs.model.xml host configuration) ---

    ("cpp", "js_basic", [JS_HOST_KW, "-", "-", "-"], "-",
     b"'use strict';\n"
     b"const PI = Math.PI;\n"
     b"let counter = 0;\n"
     b"\n"
     b"// compute a greeting\n"
     b"function greet(name = 'world') {\n"
     b"\tvar msg = 'Hello, ' + name + '!';\n"
     b"\treturn msg;\n"
     b"}\n"
     b"\n"
     b"const add = (a, b) => a + b;\n"
     b"\n"
     b"class Shape {\n"
     b"\tconstructor(name) {\n"
     b"\t\tthis.name = name;\n"
     b"\t\tthis.$area = 0;\n"
     b"\t}\n"
     b"\tdescribe() {\n"
     b"\t\treturn `Shape: ${this.name}`;\n"
     b"\t}\n"
     b"}\n"
     b"\n"
     b"let items = [1, 2, 3].map(function (n) { return n * 2; });\n"
     b"if (counter === 0 && items.length > 0) {\n"
     b"\tcounter += items[0];\n"
     b"} else {\n"
     b"\tcounter--;\n"
     b"}\n"
     b"switch (counter) {\n"
     b"\tcase 0: break;\n"
     b"\tdefault: counter = null;\n"
     b"}\n"
     b"try {\n"
     b"\tthrow new Error('oops');\n"
     b"} catch (e) {\n"
     b"\tconsole.error(e.message);\n"
     b"}\n"
     b"export default greet;\n"),
    ("cpp", "js_regex_literals", [JS_HOST_KW, "-", "-", "-"], "-",
     b"let re1 = /ab+c/gi;\n"
     b"let re2 = /^colou?r$/;\n"
     b"let re3 = /a\\/b[0-9/x]*/;\n"
     b"let re4 = /[\\d]+/;\n"
     b"let flags = /x/gimsuy;\n"
     b"let upper = /x/Gi;\n"
     b"let split = 'a,b'.split(/,/);\n"
     b"function find(s) { return /xyz/.test(s); }\n"
     b"let quotient = 10 / 2 / 5;\n"
     b"let afterIdent = quotient / 3;\n"
     b"let afterParen = Math.round(3.7) / 2;\n"
     b"let afterBracket = arr[1] / 4;\n"
     b"let postInc = i++ / 2;\n"
     b"let plusRe = x + /re/;\n"
     b"let broken = / ;\n"
     b"let keep = x / y;\n"),
    ("cpp", "js_template_literals", [JS_HOST_KW, "-", "-", "-"],
     "lexer.cpp.backquoted.strings=2;lexer.cpp.escape.sequence=1",
     b"let name = 'world';\n"
     b"let t1 = `plain`;\n"
     b"let t2 = `hello ${name}!`;\n"
     b"let t3 = `sum: ${a + b} nested: ${ {key: 'v'}.key }`;\n"
     b"let t4 = `line1\n"
     b"line2 ${`inner ${x}`} end`;\n"
     b"let t5 = `escaped \\` and \\${not}`;\n"
     b"function tag(strings, value) {\n"
     b"\treturn strings[0] + value;\n"
     b"}\n"
     b"let t6 = tag`tagged ${42}`;\n"),
    ("cpp", "js_continuation", [JS_HOST_KW, "-", "-", "-"],
     "lexer.cpp.continuation.only.in.strings=1",
     b"let s = 'one \\\n"
     b"two';\n"
     b"let code = x + \\\n"
     b"y;\n"
     b"let t = 'a\\n\tb';\n"),
    ("cpp", "js_folding", [JS_HOST_KW, "-", "-", "-"],
     "fold=1;fold.compact=1;fold.comment=1",
     b"class Widget {\n"
     b"\tconstructor(id) {\n"
     b"\t\tthis.id = id;\n"
     b"\t}\n"
     b"\t// render method\n"
     b"\trender() {\n"
     b"\t\tif (this.id) {\n"
     b"\t\t\tshow(this.id);\n"
     b"\t\t}\n"
     b"\t}\n"
     b"}\n"
     b"/* block comment\n"
     b"   spanning lines */\n"
     b"function standalone(a, b) {\n"
     b"\treturn a ? b : a;\n"
     b"}\n"
     b"let arrow = (x) => {\n"
     b"\treturn x * 2;\n"
     b"};\n"),
    ("cpp", "ts_basic", [TS_HOST_KW, TS_HOST_TYPE, "-", "-"], "-",
     b"interface User {\n"
     b"\treadonly id: number;\n"
     b"\tname: string;\n"
     b"\temail?: string;\n"
     b"}\n"
     b"\n"
     b"type Result<T> = { ok: true; value: T } | { ok: false; error: string };\n"
     b"\n"
     b"enum Color { Red, Green, Blue = 2 }\n"
     b"\n"
     b"abstract class Animal<T extends object> {\n"
     b"\tprotected name: string;\n"
     b"\tconstructor(name: string) {\n"
     b"\t\tthis.name = name;\n"
     b"\t}\n"
     b"\tabstract speak(): string;\n"
     b"}\n"
     b"\n"
     b"class Dog extends Animal<Record<string, never>> {\n"
     b"\tspeak(): string {\n"
     b"\t\treturn `Woof`;\n"
     b"\t}\n"
     b"}\n"
     b"\n"
     b"function identity<T>(arg: T): T {\n"
     b"\treturn arg;\n"
     b"}\n"
     b"\n"
     b"let value: unknown = identity<string>('hi');\n"
     b"let cast = value as string;\n"
     b"const tuple: [number, string] = [1, 'one'];\n"
     b"export default Dog;\n"),
    ("cpp", "ts_folding", [TS_HOST_KW, TS_HOST_TYPE, "-", "-"],
     "fold=1;fold.compact=1;fold.preprocessor=1",
     b"interface Config {\n"
     b"\tretries: number;\n"
     b"\theaders: Record<string, string>;\n"
     b"}\n"
     b"\n"
     b"function load(cfg: Config): void {\n"
     b"\tif (cfg.retries > 0) {\n"
     b"\t\tfor (let i = 0; i < cfg.retries; i++) {\n"
     b"\t\t\tretry(i);\n"
     b"\t\t}\n"
     b"\t} else {\n"
     b"\t\tfail();\n"
     b"\t}\n"
     b"}\n"
     b"// TODO: cache results\n"
     b"let done = false;\n"),

    # --- C#, Java, Go and Objective-C (also served by the cpp lexer, keyword
    # sets from the bundled Notepad++ langs.model.xml host configuration) ---

    ("cpp", "cs_basic", [CS_HOST_KW, CS_HOST_TYPE, "-", "-"], "-",
     b'using System;\n'
     b'using System.Collections.Generic;\n'
     b'\n'
     b'namespace App.Core\n'
     b'{\n'
     b'\tpublic sealed class Service : IDisposable\n'
     b'\t{\n'
     b'\t\tprivate readonly Dictionary<string, int> counts = new();\n'
     b'\n'
     b'\t\tpublic int Total { get; private set; }\n'
     b'\n'
     b'\t\tpublic async Task<int> RunAsync(string input)\n'
     b'\t\t{\n'
     b'\t\t\tvar query = from item in counts\n'
     b'\t\t\t            where item.Value > 0\n'
     b'\t\t\t            orderby item.Key\n'
     b'\t\t\t            select item;\n'
     b'\t\t\t$"processed {input} at {DateTime.Now:O}";\n'
     b'\t\t\t@"verbatim ""quoted"" path";\n'
     b'\t\t\tint? maybe = null;\n'
     b'\t\t\treturn await Task.FromResult(Total);\n'
     b'\t\t}\n'
     b'\n'
     b'\t\tpublic void Dispose() { }\n'
     b'\t}\n'
     b'}\n'),
    ("cpp", "java_basic", [JAVA_HOST_KW, JAVA_HOST_TYPE, "-", "-"], "-",
     b'import java.util.List;\n'
     b'import java.util.Map;\n'
     b'\n'
     b'public final class Registry<T extends Comparable<T>> {\n'
     b'\tprivate final Map<String, List<T>> items = new java.util.HashMap<>();\n'
     b'\n'
     b'\t@Override\n'
     b'\tpublic synchronized void add(String key, T value) {\n'
     b'\t\tassert key != null : "key required";\n'
     b'\t\titems.computeIfAbsent(key, k -> new java.util.ArrayList<>()).add(value);\n'
     b'\t}\n'
     b'\n'
     b'\tinterface Visitor<R> {\n'
     b'\t\tR visit(T item);\n'
     b'\t}\n'
     b'\n'
     b'\tenum Mode { READ, WRITE, APPEND }\n'
     b'\n'
     b'\tstatic <R> R fold(List<T> list, R seed, Visitor<R> v) {\n'
     b'\t\tfor (T item : list) {\n'
     b'\t\t\tseed = v.visit(item);\n'
     b'\t\t}\n'
     b'\t\treturn seed;\n'
     b'\t}\n'
     b'}\n'),
    ("cpp", "go_basic", [GO_HOST_KW, GO_HOST_TYPE, GO_HOST_FUNC, "-"],
     "lexer.cpp.backquoted.strings=1",
     b'package main\n'
     b'\n'
     b'import "fmt"\n'
     b'\n'
     b'type Server struct {\n'
     b'\tHost    string\n'
     b'\tPort    uint16\n'
     b'\tOptions map[string]string `json:"host"`\n'
     b'}\n'
     b'\n'
     b'func (s *Server) Listen(ch <-chan int, done chan<- bool) {\n'
     b'\tgo func() {\n'
     b'\t\tfor v := range ch {\n'
     b'\t\t\tif v == 0 {\n'
     b'\t\t\t\tcontinue\n'
     b'\t\t\t}\n'
     b'\t\t\tdefer fmt.Println("value", v)\n'
     b'\t\t}\n'
     b'\t\tdone <- true\n'
     b'\t}()\n'
     b'}\n'
     b'\n'
     b'func main() {\n'
     b'\tvar s = Server{Host: "localhost", Port: 8080}\n'
     b'\tch := make(chan int, 10)\n'
     b'\ts.Listen(ch, make(chan bool))\n'
     b'}\n'),
    ("cpp", "objc_basic", [OBJC_HOST_KW, OBJC_HOST_KW2, OBJC_HOST_TYPE, OBJC_HOST_TYPE2], "-",
     b'#import <Foundation/Foundation.h>\n'
     b'\n'
     b'@interface Shape : NSObject\n'
     b'@property (nonatomic, copy) NSString *name;\n'
     b'@property (readonly) double area;\n'
     b'- (id)initWithName:(NSString *)name;\n'
     b'- (void)scaleBy:(double)factor inOut:(BOOL *)flag;\n'
     b'@end\n'
     b'\n'
     b'@implementation Shape\n'
     b'- (id)initWithName:(NSString *)name {\n'
     b'\tself = [super init];\n'
     b'\tif (self != nil) {\n'
     b'\t\t_name = [name copy];\n'
     b'\t}\n'
     b'\treturn self;\n'
     b'}\n'
     b'- (double)area {\n'
     b'\treturn 0.0;\n'
     b'}\n'
     b'@end\n'),

    # The case-insensitive C++ variant shares LexCPP with `cpp`; this
    # dedicated fixture covers the nocase keyword path (previously only
    # exercised through the shared-code `cpp` fixtures).
    ("cppnocase", "case_insensitive_keywords",
     ["int return void class struct public private if else", "-", "-", "-"],
     "-",
     b"INT Main() {\n\tRETURN 0;\n}\n\nClass Foo {\nPUBLIC:\n\tINT Value;\n};\n\n"
     b"VOID f() {\n\tIF (x) { y(); } ELSE { z(); }\n}\n"),
    ("cppnocase", "basic", ["int return void char if else", "-", "-", "-"], "-",
     b"INT main() {\n\tIF (x) {\n\t\tReturn 0;\n\t}\n\tvoid y;\n}\n"),
    ("cppnocase", "mixed_case_keyword_lists", ["INT Return VOID", "-", "-", "-"], "-",
     b"int main() { INT x; RETURN 0; }\nint y = void_z;\nVOID var;\n"),
    ("cppnocase", "folding_braces", ["int return void if else", "-", "-", "-"],
     "fold=1;fold.compact=1",
     b"int main() {\n\tif (x) {\n\t\ty();\n\t}\n\treturn 0;\n}\n\nVOID g() {\n\tz();\n}\n"),

    ("python", "basic",
     ["def return class import from as if else elif while for in not and or None True False pass with try except finally raise yield lambda global is", "-", "-", "-"],
     "-",
     b"import os\nfrom sys import path as p\n\ndef hello(name):\n    # greet\n    print(f'hi {name}')\n    return None\n\nclass Foo:\n    def method(self):\n        pass\n"),
    ("python", "strings",
     ["-", "-", "-", "-"], "-",
     b"s1 = 'single'\ns2 = \"double\"\ns3 = '''triple\nline'''\ns4 = \"\"\"triple\ndouble\"\"\"\nr1 = r'raw\\n'\nrb = rb'bytes\\x00'\nub = u'unicode'\nfr = f'{1+2}'\nbr = br'rawbytes'\n"),
    ("python", "fstrings",
     ["-", "-", "-", "-"], "-",
     b'a = f"simple {x}"\nb = f"nested {d[\'key\']}"\nc = f"expr {a + f\'{inner}\'}"\nd = f"format {value:>10}"\ne = f"double {{braces}}"\nf = f\'\'\'multi\nline {x}\'\'\'\ng = f"quote-in {\':\'.join(seqs)}"\n'),
    ("python", "fstrings_pre701",
     ["-", "-", "-", "-"], "lexer.python.strings.f.pep.701=0",
     b'a = f"simple {x}"\nb = f"colon {a:b}"\nc = f"q {\'x\'}"\n'),
    ("python", "numbers",
     ["-", "-", "-", "-"], "-",
     b"a = 42\nb = 0x1F\nc = 0o777\nd = 0b1010\ne = 3.14\nf = 1e10\ng = 1.5e-3\nh = .5\ni = 10.\nj = 0XAB\nk = 0O12\nl = 0B11\n"),
    ("python", "decorators",
     ["def class", "-", "-", "-"], "-",
     b"@decorator\ndef f():\n    pass\n\n@property\ndef x(self):\n    return 1\n\na = b @ c\n"),
    ("python", "operators",
     ["-", "-", "-", "-"], "-",
     b"a = b + c - d * e / f // g % h\ni = j ** k\nl = m << n >> o\np = q & r | s ^ t\nu = ~v\nw = not x\ny = z < w or a > b and c == d != e\n"),
    ("python", "classname_defname",
     ["class def import", "-", "-", "-"], "-",
     b"class MyClass:\n    def method(self):\n        pass\n\ndef function():\n    pass\n\nimport module\nimport module as alias\n"),
    ("python", "keywords2",
     ["-", "self print open", "-", "-"], "-",
     b"self.x\nprint(y)\nfoo.open()\n"),
    ("python", "stringeol",
     ["-", "-", "-", "-"], "-",
     b"a = 'unterminated\nb = 1\nc = \"also open\nd = 2\n"),
    ("python", "comment_block",
     ["-", "-", "-", "-"], "-",
     b"## block comment\n# normal comment\na = 1\n"),
    ("python", "decorator_attributes",
     ["def", "-", "-", "-"], "lexer.python.decorator.attributes=2;lexer.python.identifier.attributes=1",
     b"@decorator.attr\ndef f():\n    pass\n\nobj.attribute = 1\n"),
    ("python", "match_case",
     ["match case", "-", "-", "-"], "-",
     b"match command:\n    case \"quit\":\n        pass\n\nx = match\ny = case\n"),
    ("python", "unicode_identifiers",
     ["-", "-", "-", "-"], "-",
     "x = 1\nd\u00e9f = 2\n\u03bb = 3\n".encode(),
     ),
    ("python", "no_unicode_identifiers",
     ["-", "-", "-", "-"], "lexer.python.unicode.identifiers=0",
     "x = 1\nd\u00e9f = 2\n\u03bb = 3\n".encode()),
    ("python", "sub_identifiers",
     ["-", "open", "-", "-"], "lexer.python.keywords2.no.sub.identifiers=1",
     b"open(x)\nfoo.open()\n"),
    ("python", "cython_keywords",
     ["cdef cpdef int class", "-", "-", "-"], "-",
     b"cdef int func(x):\n    return x\n\ncpdef int g(x):\n    pass\n\ncdef class Foo:\n    pass\n"),
    ("python", "folding",
     ["def class if else", "-", "-", "-"], "fold=1",
     b"def f():\n    x = 1\n    if x:\n        y = 2\n    return x\n\nclass C:\n    def m(self):\n        pass\n\n# comment line\nz = 3\n"),
    ("python", "folding_quotes",
     ["-", "-", "-", "-"], "fold=1;fold.quotes.python=1",
     b'a = """\nline1\nline2\n"""\nb = 1\n'),
    ("python", "folding_compact",
     ["def", "-", "-", "-"], "fold=1;fold.compact=1",
     b"def f():\n    pass\n\n\nx = 1\n"),
    ("python", "strings_over_newline",
     ["-", "-", "-", "-"], "lexer.python.strings.over.newline=1",
     b"a = 'multi\nline'\nb = 1\n"),
    ("python", "literals_disabled",
     ["-", "-", "-", "-"], "lexer.python.strings.u=0;lexer.python.strings.b=0",
     b"a = u'uni'\nb = b'bytes'\nc = 'plain'\n"),
    ("python", "no_base2or8",
     ["-", "-", "-", "-"], "lexer.python.literals.binary=0",
     b"a = 0b1010\nb = 0o777\nc = 0x1F\n"),

    ("json", "basic", ["-", "-", "-", "-"], "-",
     b'{\n  "name": "test",\n  "n": 42,\n  "f": 2.5e3,\n  "t": true,\n  "arr": [1, 2, -3]\n}\n'),
    ("json", "keywords", ["true false null", "-", "-", "-"], "-",
     b'{"a": true, "b": false, "c": null, "d": tru, "e": TRUE}\n'),
    ("json", "comments", ["-", "-", "-", "-"], "lexer.json.allow.comments=1",
     b'{\n  // line comment\n  /* block\n     comment */\n  "a": 1\n}\n'),
    ("json", "uris", ["-", "-", "-", "-"], "-",
     b'{"site": "https://example.com/path?q=1", "ftp": "ftp://files.example.org", "mail": "mailto:a@b.c"}\n'),
    ("json", "jsonld", ["-", "context id type value graph", "-", "-"], "-",
     b'{"@context": "https://schema.org", "@id": "x:1", "@type": "Thing", "x:y": 1}\n'),
    ("json", "compact_iri", ["-", "-", "-", "-"], "-",
     b'{"schema:name": "ok", "not a:iri here": "x", "bad%char:x": "y"}\n'),
    ("json", "escape_sequences", ["-", "-", "-", "-"], "lexer.json.escape.sequence=1",
     b'{"s": "a\\u0041\\tb\\nc\\\\d\\"e", "bad": "x\\q"}\n'),
    ("json", "errors", ["-", "-", "-", "-"], "-",
     b'{a: 1, "b": [1 2], "c": }\n'),
    ("json", "stringeol", ["-", "-", "-", "-"], "-",
     b'{"a": "unterminated\n}\n'),
    ("json", "propertynames", ["-", "-", "-", "-"], "-",
     b'{\n    "key" : "value",\n    "spaced key"  :  2,\n    "nested": {"in": 1},\n    "not a prop" ,\n    "escaped\\"quote": 3\n}\n'),
    ("json", "folding", ["-", "-", "-", "-"], "fold=1;fold.compact=1",
     b'{\n  "a": {\n    "b": [\n      1,\n      2\n    ]\n  },\n  "c": 3\n}\n'),
    ("json", "folding_no_compact", ["-", "-", "-", "-"], "fold=1",
     b'{\n  "a": {\n    "b": 1\n  }\n}\n'),
    ("json", "numbers", ["-", "-", "-", "-"], "-",
     b'{"ints": [0, 42, -17, +3], "floats": [1.5, -0.5e2, 1E+3, 2.5e-4], "others": [1., .5, 1e, 1e+]}\n'),
    ("diff", "unified", ["-", "-", "-", "-"], "-",
     b"diff --git a/src/main.rs b/src/main.rs\n"
     b"index 1234567..89abcde 100644\n"
     b"--- a/src/main.rs\n"
     b"+++ b/src/main.rs\n"
     b"@@ -1,4 +1,5 @@\n"
     b" fn main() {\n"
     b"-    let x = 1;\n"
     b"+    let x = 2;\n"
     b"+    let y = 3;\n"
     b"     println!(\"{}\", x);\n"
     b" }\n"),
    ("diff", "context", ["-", "-", "-", "-"], "-",
     b"*** main.c.orig\t2002-02-14 12:00:00\n"
     b"--- main.c\t2002-02-15 12:00:00\n"
     b"***************\n"
     b"*** 1,4 ****\n"
     b"  int a;\n"
     b"! int changed;\n"
     b"--- 1,5 ----\n"
     b"  int a;\n"
     b"! int changed2;\n"
     b"+ int added;\n"),
    ("diff", "comments_and_mixed", ["-", "-", "-", "-"], "-",
     b"Only in new_dir: file.txt\n"
     b"Binary files old/a.png and new/a.png differ\n"
     b"1,2c1,2\n"
     b"< old line\n"
     b"---\n"
     b"> new line\n"
     b"\n"
     b"random comment text\n"
     b"+- mixed patch marker\n"
     b"-+ removed patch add\n"
     b"-- removed patch delete\n"
     b"++ patch add\n"
     b"+- patch delete\n"),
    ("diff", "folding", ["-", "-", "-", "-"], "fold=1",
     b"diff --git a/a.txt b/a.txt\n"
     b"--- a/a.txt\n"
     b"+++ b/a.txt\n"
     b"@@ -1,2 +1,2 @@\n"
     b"-old\n"
     b"+new\n"
     b"diff --git a/b.txt b/b.txt\n"
     b"--- a/b.txt\n"
     b"+++ b/b.txt\n"
     b"@@ -1 +1 @@\n"
     b"-x\n"
     b"+y\n"),

    ("props", "basic", ["-", "-", "-", "-"], "-",
     b"# comment line\n"
     b"! another comment\n"
     b"; ini style comment\n"
     b"key=value\n"
     b"key2 : value2\n"
     b"[section]\n"
     b"@default.key=default.value\n"
     b"  indented.key = value\n"),
    ("props", "no_initial_spaces", ["-", "-", "-", "-"], "lexer.props.allow.initial.spaces=0",
     b"# comment\n"
     b"  indented = continuation\n"
     b"top = level\n"),
    ("props", "folding", ["-", "-", "-", "-"], "fold=1",
     b"[section1]\n"
     b"a=1\n"
     b"b=2\n"
     b"[section2]\n"
     b"c=3\n"
     b"\n"
     b"d=4\n"),

    ("makefile", "basic", ["include", "-", "-", "-"], "-",
     b"# comment\n"
     b"CC = gcc\n"
     b"CFLAGS := -Wall\n"
     b"TARGET = app\n"
     b"\n"
     b"$(TARGET): main.c\n"
     b"\t$(CC) $(CFLAGS) -o $(TARGET) main.c\n"
     b"\n"
     b"!special directive\n"
     b"include other.mk\n"
     b".PHONY: clean\n"),
    ("makefile", "ideol", ["-", "-", "-", "-"], "-",
     b"VAR = $(UNCLOSED\n"
     b"X = $(A) and $(B) ok\n"
     b"Y = $ works\n"),
    ("makefile", "targets_vs_assignments", ["-", "-", "-", "-"], "-",
     b"all: dep1 dep2\n"
     b"VAR := immediate\n"
     b"VAR2 = lazy\n"
     b"target2: \n"
     b"\techo done\n"),

    ("markdown", "headers_and_lists", ["-", "-", "-", "-"], "-",
     b"# Header 1\n"
     b"## Header 2\n"
     b"### Header 3\n"
     b"\n"
     b"- item one\n"
     b"* item two\n"
     b"+ item three\n"
     b"1. first\n"
     b"12. twelfth\n"
     b"7. not a list\n"
     b"\n"
     b"#. pandoc ordered\n"),
    ("markdown", "emphasis_and_code", ["-", "-", "-", "-"], "-",
     b"This is *emphasized* and **strong** and _em2_ and __strong2__.\n"
     b"\n"
     b"Inline `code` and ``double tick ` with tick`` here.\n"
     b"\n"
     b"~~strikeout~~ text\n"
     b"\n"
     b"A [link](http://example.com) and an ![image](img.png)\n"
     b"\n"
     b"Reference [link][ref] and [ref]: http://x.org\n"),
    ("markdown", "hrule_and_quote", ["-", "-", "-", "-"], "-",
     b"Text above.\n"
     b"\n"
     b"---\n"
     b"\n"
     b"> quoted text\n"
     b"> more quote\n"
     b"\n"
     b"***\n"
     b"\n"
     b"___\n"),
    ("markdown", "codeblocks", ["-", "-", "-", "-"], "-",
     b"Intro text.\n"
     b"\n"
     b"~~~\n"
     b"code line 1\n"
     b"code line 2\n"
     b"~~~\n"
     b"\n"
     b"more text *not emphasized*\n"),
    ("markdown", "front_matter", ["-", "-", "-", "-"], "-",
     b"---\n"
     b"title: My Post\n"
     b"author: jane\n"
     b"---\n"
     b"\n"
     b"# Title\n"
     b"Body text.\n"),
    ("markdown", "setext_headers", ["-", "-", "-", "-"], "-",
     b"Title text\n"
     b"===\n"
     b"\n"
     b"Subtitle\n"
     b"---\n"
     b"\n"
     b"Not header\n"
     b"\n"
     b"---\n"
     b"\n"
     b"after\n"),
    ("markdown", "header_eolfill", ["-", "-", "-", "-"], "lexer.markdown.header.eolfill=1",
     b"# Header with eol fill\n"
     b"## Second level\n"
     b"text\n"),

    ("yaml", "basic", ["true false null yes no on off", "-", "-", "-"], "-",
     b"# top comment\n"
     b"name: value\n"
     b"number: 42\n"
     b"float: 3.14\n"
     b"enabled: true\n"
     b"nothing: null\n"
     b"nested:\n"
     b"  child: deep value\n"
     b"  list:\n"
     b"    - one\n"
     b"    - two\n"),
    ("yaml", "text_blocks", ["-", "-", "-", "-"], "-",
     b"literal: |\n"
     b"  line one\n"
     b"  line two\n"
     b"\n"
     b"folded: >\n"
     b"  folded text\n"
     b"  continues\n"
     b"after: done\n"),
    ("yaml", "quotes_and_refs", ["-", "-", "-", "-"], "-",
     b"quoted: \"has # not comment\"\n"
     b"single: 'also quoted'\n"
     b"anchored: &anchor value\n"
     b"referenced: *anchor\n"
     b"trailing: value # trailing comment\n"
     b"key with spaces: v # comment here\n"),
    ("yaml", "documents_and_errors", ["-", "-", "-", "-"], "-",
     b"---\n"
     b"doc1: value\n"
     b"...\n"
     b"---\n"
     b"doc2: start\n"
     b"\tbad: tab error\n"
     b"ok: fine\n"
     b"text: | keep\n"
     b"  body\n"),
    ("yaml", "folding", ["-", "-", "-", "-"], "fold=1",
     b"root:\n"
     b"  a: 1\n"
     b"  b: 2\n"
     b"  c:\n"
     b"    d: 3\n"
     b"# comment block start\n"
     b"# more comment\n"
     b"tail: end\n"),
    ("yaml", "folding_comments", ["-", "-", "-", "-"], "fold=1;fold.comment.yaml=1",
     b"# block one\n"
     b"# block one more\n"
     b"key: value\n"
     b"# block two\n"
     b"# two more\n"
     b"# three\n"
     b"end: 1\n"),
    ("css", "basic", ["-", "-", "-", "-"], "-",
     b"body {\n"
     b"  margin: 0;\n"
     b"  color: #ff0000;\n"
     b"  background: url(\"img.png\");\n"
     b"}\n"
     b"\n"
     b".class #id\n"
     b"{\n"
     b"  font: 12px \"Helvetica\", sans-serif;\n"
     b"  width: 50% !important;\n"
     b"}\n"),
    ("css", "selectors", ["-", "-", "-", "-"], "-",
     b"a:hover, a:focus { color: red; }\n"
     b"div > p + span ~ em { margin: 0; }\n"
     b"*[hidden] { display: none; }\n"
     b"input[type=\"text\"] { border: 1px; }\n"
     b"::selection { background: yellow; }\n"
     b"a::before { content: \"x\"; }\n"),
    ("css", "at_rules", ["media", "-", "-", "-"], "-",
     b"@import url(\"other.css\");\n"
     b"@media screen {\n"
     b"  body { color: blue; }\n"
     b"}\n"
     b"@charset \"utf-8\";\n"
     b"@font-face { font-family: X; }\n"),
    ("css", "comments_and_strings", ["-", "-", "-", "-"], "-",
     b"/* block comment */\n"
     b"a { /* inner */ color: /* mid */ red; }\n"
     b"b { content: \"string with /* inside\"; }\n"
     b"c { content: 'single'; }\n"
     b"d { background: url(http://example.com/a.png); }\n"),
    ("css", "scss", ["-", "-", "-", "-"], "lexer.css.scss.language=1",
     b"$primary-color: #333;\n"
     b"\n"
     b".wrapper {\n"
     b"  color: $primary-color;\n"
     b"\n"
     b"  .nested {\n"
     b"    border: 1px;\n"
     b"  }\n"
     b"\n"
     b"  &:hover {\n"
     b"    color: red;\n"
     b"  }\n"
     b"}\n"
     b"// line comment\n"),
    ("css", "folding", ["-", "-", "-", "-"], "fold=1;fold.compact=1",
     b".outer {\n"
     b"  color: red;\n"
     b"\n"
     b"  .inner {\n"
     b"    margin: 0;\n"
     b"  }\n"
     b"}\n"
     b"@media screen {\n"
     b"  .x { top: 0; }\n"
     b"}\n"),
    ("css", "folding_comment", ["-", "-", "-", "-"], "fold=1;fold.comment=1",
     b"/* comment block\n"
     b"   spanning lines */\n"
     b".a { color: red; }\n"
     b"/* another\n"
     b"   block */\n"
     b"b { top: 0; }\n"),

    ("lua", "basic", ["function end if then else do for while return local", "print pairs ipairs", "-", "-"], "-",
     b"-- line comment\n"
     b"local function greet(name)\n"
     b"  print(\"hello \" .. name)\n"
     b"end\n"
     b"\n"
     b"--[[ block comment ]]\n"
     b"for i = 1, 10 do\n"
     b"  if i % 2 == 0 then print(i) end\n"
     b"end\n"
     b"greet(\"world\")\n"),
    ("lua", "long_strings", ["-", "-", "-", "-"], "-",
     b"s1 = [[simple long]]\n"
     b"s2 = [=[with ]=] inside... no wait]\n"
     b"--[[ block comment with ]] end\n"
     b"t = {}\n"
     b"x = 1\n"),
    ("lua", "numbers_and_strings", ["-", "-", "-", "-"], "-",
     b"a = 42\n"
     b"b = 0x1F\n"
     b"c = 3.14\n"
     b"d = 1e10\n"
     b"e = .5\n"
     b"f = 1E+3\n"
     b"s1 = \"double\\\ncontinued\"\n"
     b"s2 = 'single\\z\n   escaped'\n"
     b"u = \"unterminated\n"
     b"after = 1\n"),
    ("lua", "labels_and_goto", ["goto do end", "-", "-", "-"], "-",
     b"::top::\n"
     b"do return end\n"
     b":: done ::\n"
     b"goto skip\n"
     b"print(\"dead\")\n"
     b"::skip::\n"),
    ("lua", "word_lists", ["-", "print", "string", "-"], "-",
     b"print(string.format(\"%d\", 42))\n"
     b"os.time()\n"
     b"table.insert(t, 1)\n"),
    ("lua", "folding", ["function end if do", "-", "-", "-"], "fold.compact=0",
     b"function f(x)\n"
     b"  if x then\n"
     b"    do\n"
     b"      return 1\n"
     b"    end\n"
     b"  end\n"
     b"end\n"
     b"\n"
     b"while true do\n"
     b"  break\n"
     b"end\n"),
    ("lua", "folding_compact", ["function end", "-", "-", "-"], "fold.compact=1",
     b"function g()\n"
     b"  local t = {1, 2, 3}\n"
     b"end\n"
     b"\n"
     b"x = [[literal\nstring]]\n"),

    # ---- batch ----
    ("batch", "basic",
     ["if for in do goto call set echo exist errorlevel not else", "del copy dir md rd cls start", "-", "-"], "-",
     b"@echo off\n"
     b"rem a simple batch script\n"
     b"setlocal\n"
     b"set NAME=value\n"
     b"echo %NAME%\n"
     b"if exist file.txt (\n"
     b"  del file.txt\n"
     b")\n"
     b"for %%i in (1 2 3) do echo %%i\n"
     b"goto :eof\n"
     b":label\n"
     b"echo done\n"),
    ("batch", "labels_and_comments",
     ["-", "-", "-", "-"], "-",
     b":: fake label comment\n"
     b":real label\n"
     b"echo after\n"
     b":: with : colon inside\n"
     b"  : indented label\n"
     b":\n"
     b"goto label\n"),
    ("batch", "variables",
     ["-", "-", "-", "-"], "-",
     b"%1 %2 %*\n"
     b"%PATH%\n"
     b"set x=%TEMP%\\sub\n"
     b"%%i %%~fi %~dp0\n"
     b"%%a\n"
     b"100%% done\n"
     b"!VAR! !x\n"),
    ("batch", "operators_and_pipes",
     ["echo if", "-", "-", "-"], "-",
     b"echo a | echo b\n"
     b"dir > list.txt 2>&1\n"
     b"if %a% == %b% echo equal\n"
     b"if not exist x ( echo y ) else echo z\n"
     b"copy a.txt + b.txt out.txt\n"
     b"echo escaped ^| pipe\n"
     b"echo \"quoted | pipe\"\n"),
    ("batch", "commands_and_externals",
     ["echo goto call set", "notepad regedit cmd mytool.exe", "-", "-"], "-",
     b"notepad\n"
     b"notepad.exe\n"
     b".\\mytool.exe /switch\n"
     b"call :subroutine arg1\n"
     b"call other.bat\n"
     b"start /min cmd.exe\n"
     b"cd.\\subdir\n"
     b"md. newdir\n"
     b"dir|sort\n"
     b"echo:text\n"),
    ("batch", "line_continuation",
     ["echo set", "-", "-", "-"], "-",
     b"set LONG=value1 ^\n"
     b"value2 ^\n"
     b"value3\n"
     b"echo one ^\n"
     b"two\n"
     b"echo regular line\n"),
    ("batch", "drive_change",
     ["-", "-", "-", "-"], "-",
     b"C:\n"
     b"C:\\subdir\n"
     b"D: other\n"
     b"Z:\n"
     b"echo C:\\ path\n"),
    ("batch", "quoted_words",
     ["echo", "-", "-", "-"], "-",
     b"echo \"string with spaces\"\n"
     b"echo 'single quoted'\n"
     b"echo a\"b\"c\n"
     b"set \"VAR=with spaces\"\n"
     b"echo \"unterminated\n"),

    # ---- sql ----
    ("sql", "basic",
     ["select from where and or not null insert into values update set delete create table view drop alter join inner left right outer on group by order having as distinct union", "-", "-", "-"], "-",
     b"SELECT id, name FROM users\n"
     b"WHERE age > 18 AND name <> ''\n"
     b"ORDER BY name;\n"
     b"\n"
     b"INSERT INTO users (id, name) VALUES (1, 'Bob');\n"
     b"\n"
     b"CREATE TABLE t (\n"
     b"  id INTEGER PRIMARY KEY,\n"
     b"  name VARCHAR(100)\n"
     b");\n"),
    ("sql", "comments",
     ["-", "-", "-", "-"], "-",
     b"-- line comment\n"
     b"SELECT 1; -- trailing comment\n"
     b"/* block comment */\n"
     b"/* multi\n"
     b"   line */\n"
     b"/** doc comment @param x */\n"
     b"/*! mysql hint */\n"
     b"SELECT /* inline */ 2;\n"),
    ("sql", "strings_and_numbers",
     ["-", "-", "-", "-"], "-",
     b"SELECT 'single', \"double\" FROM t;\n"
     b"SELECT 'it''s';\n"
     b"SELECT 1, 1.5, .5, 1e10, 1E-3, -2, +3;\n"
     b"SELECT 'unterminated;\n"
     b"SELECT \"quoted ident\";\n"
     b"SELECT q'[bracket q]', q'{brace}', Q'<angle>';\n"),
    ("sql", "pldoc",
     ["-", "-", "param return since author", "-", "-", "-", "-"], "-",
     b"/**\n"
     b" * Does something.\n"
     b" * @param x the value\n"
     b" * @return nothing\n"
     b" */\n"
     b"SELECT 1;\n"),
    ("sql", "sqlplus",
     ["-", "-", "-", "rem prompt set show", "-", "-", "-"], "-",
     b"REM a sqlplus comment\n"
     b"PROMPT hello\n"
     b"SET pagesize 100\n"
     b"SHOW user\n"
     b"SELECT 1;\n"
     b"REM everything follows\n"),
    ("sql", "props_backticks_numbersign",
     ["select from", "-", "-", "-"], "lexer.sql.backticks.identifier=1;lexer.sql.numbersign.comment=1;sql.backslash.escapes=1",
     b"SELECT `weird ident` FROM `tbl`;\n"
     b"# hash comment\n"
     b"SELECT 'a\\'b';\n"
     b"SELECT \"d\\\"q\";\n"),
    ("sql", "props_dotted",
     ["select from where", "-", "-", "-"], "lexer.sql.allow.dotted.word=1",
     b"SELECT schema.table.column FROM db.schema.table;\n"
     b"SELECT plain FROM t;\n"),
    ("sql", "folding_begin_end",
     ["if then else elsif begin end loop case when", "-", "-", "-"], "fold=1;fold.compact=1;fold.sql.only.begin=1",
     b"BEGIN\n"
     b"  SELECT 1;\n"
     b"END;\n"
     b"\n"
     b"CREATE PROCEDURE p AS\n"
     b"BEGIN\n"
     b"  IF x THEN\n"
     b"    SELECT 2;\n"
     b"  END IF;\n"
     b"END;\n"),
    ("sql", "folding_full",
     ["if then else elsif begin end loop case when select from merge matched exception declare function procedure package exit", "-", "-", "-"], "fold=1;fold.sql.at.else=1",
     b"SELECT a FROM (\n"
     b"  SELECT b FROM t\n"
     b");\n"
     b"DECLARE\n"
     b"  x NUMBER;\n"
     b"BEGIN\n"
     b"  CASE\n"
     b"    WHEN x = 1 THEN\n"
     b"      NULL;\n"
     b"    ELSE\n"
     b"      NULL;\n"
     b"  END CASE;\n"
     b"EXCEPTION\n"
     b"  WHEN OTHERS THEN\n"
     b"    NULL;\n"
     b"END;\n"
     b"MERGE INTO t\n"
     b"USING s ON (t.id = s.id)\n"
     b"WHEN MATCHED THEN\n"
     b"  UPDATE SET t.a = s.a;\n"
     b"CREATE VIEW v AS\n"
     b"SELECT * FROM t;\n"),
    ("sql", "folding_comments",
     ["-", "-", "-", "-"], "fold=1;fold.comment=1;fold.compact=1",
     b"-- comment block start\n"
     b"-- more comment\n"
     b"SELECT 1;\n"
     b"/* stream comment\n"
     b"   continues */\n"
     b"-- single\n"
     b"-- pair one\n"
     b"-- pair two\n"),

    # ---- bash ----
    ("bash", "basic",
     ["if then else elif fi for while do done case esac in function select until time", "-", "-", "-"], "-",
     b"#!/bin/bash\n"
     b"# comment\n"
     b"if [ -f file ]; then\n"
     b"  echo hello\n"
     b"fi\n"
     b"for i in 1 2 3; do\n"
     b"  echo $i\n"
     b"done\n"
     b"while true; do break; done\n"
     b"case $x in\n"
     b"  a) echo a ;;\n"
     b"  *) echo other ;;\n"
     b"esac\n"),
    ("bash", "strings",
     ["-", "-", "-", "-"], "-",
     b"echo \"double quoted $var\"\n"
     b"echo 'single quoted $var'\n"
     b"echo $'c-string \\n'\n"
     b"echo $\"locale string\"\n"
     b"echo \"nested `backtick` inside\"\n"
     b"echo \"unterminated\n"),
    ("bash", "scalars",
     ["echo", "-", "-", "-"], "-",
     b"echo $var\n"
     b"echo ${var}\n"
     b"echo ${var:-default}\n"
     b"echo $1 $2 $@ $* $# $? $! $$ $- $_\n"
     b"echo $ \n"
     b"echo ${\n"
     b"echo $[1+2]\n"),
    ("bash", "arithmetic",
     ["echo let", "-", "-", "-"], "-",
     b"echo $((1 + 2 * 3))\n"
     b"echo $[x + 1]\n"
     b"((x = y + 1))\n"
     b"if (( a > b )); then echo yes; fi\n"
     b"let x=1+2\n"),
    ("bash", "backticks_and_cmdsub",
     ["echo", "-", "-", "-"], "-",
     b"echo `date`\n"
     b"echo `echo nested \\`echo inner\\``\n"
     b"echo $(date)\n"
     b"echo $(echo $(echo deep))\n"
     b"echo $( ( subshell ) )\n"),
    ("bash", "heredocs",
     ["echo cat", "-", "-", "-"], "-",
     b"cat <<EOF\ntext $var here\nEOF\n"
     b"cat <<-INDENT\n\tindented\n\tINDENT\n"
     b"cat <<'QUOTED'\nno $expansion here\nQUOTED\n"
     b"cat <<\"DQ\"\n\"quoted delim\"\nDQ\n"
     b"cat <<< string\n"),
    ("bash", "globs_and_tests",
     ["echo test", "-", "-", "-"], "-",
     b"ls *(x)\n"
     b"ls +(y)\n"
     b"echo not@(glob\n"
     b"[ -f file ]\n"
     b"[[ -f file && -r file ]]\n"
     b"test -x file\n"
     b"[ -1 invalid-op ]\n"
     b"x=-option\n"),
    ("bash", "operators_and_numbers",
     ["echo", "-", "-", "-"], "-",
     b"x=10\n"
     b"echo 0x1f 010 2#1010 10#99 64#z 99#1\n"
     b"echo 1.5 2.5.5 1e10\n"
     b"a=1; a+=2; a++\n"
     b"echo a|b & c;d\n"
     b"echo ((a)b)\n"),
    ("bash", "line_continuation_and_options",
     ["echo", "-", "-", "-"], "-",
     b"echo one \\\n"
     b"two \\\n"
     b"three\n"
     b"echo \\\n"
     b"echo \\ \\\n"
     b"echo done\n"),
    ("bash", "command_substitution_inside",
     ["echo", "-", "-", "-"], "lexer.bash.command.substitution=1",
     b"echo $(date)\n"
     b"echo $(echo nested $var)\n"
     b"echo $(cmd1 | cmd2 > file)\n"),
    ("bash", "command_substitution_track",
     ["echo", "-", "-", "-"], "lexer.bash.command.substitution=2",
     b"echo $(date)\n"
     b"echo $(echo $(echo deep))\n"
     b"echo $((1+2))\n"),
    ("bash", "styling_inside",
     ["echo", "-", "-", "-"], "lexer.bash.styling.inside.string=1;lexer.bash.styling.inside.backticks=1;lexer.bash.styling.inside.parameter=1;lexer.bash.styling.inside.heredoc=1",
     b"echo \"inner `cmd` and ${var}\"\n"
     b"echo `echo \"quoted\"`\n"
     b"echo ${x:-\"default\"}\n"
     b"cat <<EOF\nheredoc `cmd` ${var}\nEOF\n"),
    ("bash", "special_parameter_prop",
     ["echo", "-", "-", "-"], "lexer.bash.special.parameter=abc",
     b"echo $a $b $c $d $@\n"
     b"echo ${a}\n"),
    ("bash", "nested_backticks_off",
     ["echo", "-", "-", "-"], "lexer.bash.nested.backticks=0",
     b"echo `echo \\`inner\\``\n"
     b"echo `outer \\`inner\\` done`\n"),
    ("bash", "folding",
     ["if then else elif fi for while do done case esac in function", "-", "-", "-"], "fold=1;fold.compact=1",
     b"#!/bin/bash\n"
     b"if [ -f x ]; then\n"
     b"  echo one\n"
     b"else\n"
     b"  echo two\n"
     b"fi\n"
     b"for i in 1 2\n"
     b"do\n"
     b"  echo $i\n"
     b"done\n"
     b"echo end\n"),
    ("bash", "folding_comments_compact",
     ["if then fi", "-", "-", "-"], "fold=1;fold.comment=1;fold.compact=1",
     b"# comment block start\n"
     b"# more comments\n"
     b"# and more\n"
     b"if true; then\n"
     b"  echo x\n"
     b"fi\n"
     b"main() {\n"
     b"  echo {\n"
     b"  echo }\n"
     b"}\n"),

    # ---- pascal ----
    ("pascal", "basic",
     ["program begin end var procedure function if then else while do repeat until for to", "-", "-", "-"], "-",
     b"program Hello;\n"
     b"{ block comment }\n"
     b"(* another comment *)\n"
     b"// line comment\n"
     b"var\n"
     b"  X: Integer;\n"
     b"begin\n"
     b"  X := 42;\n"
     b"  WriteLn('Hello, world!');\n"
     b"end.\n"),
    ("pascal", "numbers_and_strings",
     ["-", "-", "-", "-"], "-",
     b"x := 42; y := 3.14; z := -2; w := +5;\n"
     b"h := $1F;\n"
     b"s := 'single';\n"
     b"t := 'it''s';\n"
     b"c := #65;\n"
     b"u := 'unterminated\n"),
    ("pascal", "preprocessor_and_smart",
     ["begin end property read write default stored add remove", "-", "-", "-"],
     "lexer.pascal.smart.highlighting=1",
     b"{$MODE DELPHI}\n"
     b"type\n"
     b"  TFoo = class\n"
     b"  private\n"
     b"    FV: Integer;\n"
     b"  public\n"
     b"    property Value: Integer read FV write FV default 0;\n"
     b"    property Name: string read FName write FName stored true;\n"
     b"  end;\n"),
    ("pascal", "smart_off",
     ["property read write default stored", "-", "-", "-"],
     "lexer.pascal.smart.highlighting=0",
     b"property Value: Integer read FV write FV default 0;\n"
     b"property Name: string index 1;\n"),
    ("pascal", "asm_block",
     ["asm begin end mov xor", "-", "-", "-"], "-",
     b"begin\n"
     b"  asm\n"
     b"    mov eax, 1\n"
     b"    xor ebx, ebx\n"
     b"    @loop:\n"
     b"    dec eax\n"
     b"    jnz @loop\n"
     b"  end;\n"
     b"end.\n"),
    ("pascal", "multiline_string",
     ["-", "-", "-", "-"], "-",
     b"s := '''first\n"
     b"second\n"
     b"''';\n"
     b"t := '''''\n"
     b"five quotes\n"
     b"''''';\n"
     b"q := '''no end\n"),
    ("pascal", "folding",
     ["begin end case record class interface try", "-", "-", "-"],
     "fold=1;fold.compact=1;fold.preprocessor=1;fold.comment=1",
     b"{$IFDEF UNICODE}\n"
     b"{$IFNDEF TEST}\n"
     b"type\n"
     b"  TMyClass = class(TObject)\n"
     b"  private\n"
     b"    { stream comment\n"
     b"      continues }\n"
     b"    procedure P;\n"
     b"  end;\n"
     b"{$ENDIF}\n"
     b"{$ENDIF}\n"
     b"implementation\n"
     b"\n"
     b"procedure TMyClass.P;\n"
     b"begin\n"
     b"  case x of\n"
     b"    1: begin\n"
     b"      y;\n"
     b"    end;\n"
     b"  end;\n"
     b"  record case ignored\n"
     b"  try\n"
     b"    z;\n"
     b"  except\n"
     b"  end;\n"
     b"end;\n"),
    ("pascal", "folding_declarations",
     ["type class interface dispinterface procedure function of", "-", "-", "-"],
     "fold=1",
     b"type\n"
     b"  TForward = class;\n"
     b"  TEvent = procedure(Sender: TObject) of object;\n"
     b"  TSimple = class(TObject);\n"
     b"  TMethod = class\n"
     b"  public\n"
     b"    class procedure CP;\n"
     b"    class function CF: Integer;\n"
     b"    class property CPV: Integer read F;\n"
     b"    class var CV: Integer;\n"
     b"    class operator Add(a: TMethod): TMethod;\n"
     b"  end;\n"
     b"  IForward = interface;\n"
     b"  IReal = interface\n"
     b"    procedure P;\n"
     b"  end;\n"
     b"  IDisp = dispinterface;\n"),

    # ---- powershell ----
    ("powershell", "basic",
     ["if else elseif switch foreach while do for function return filter in break continue", "get-childitem write-host get-content", "gps gc gci", "-", "-", "-"], "-",
     b"# comment\n"
     b"if ($true) {\n"
     b"  Write-Host 'hello'\n"
     b"} else {\n"
     b"  $x = Get-Content file.txt\n"
     b"  gps\n"
     b"}\n"
     b"foreach ($i in 1..10) { $sum += $i }\n"),
    ("powershell", "strings_and_heres",
     ["-", "-", "-", "-"], "-",
     b"$a = \"double `\"escaped`\" $var\"\n"
     b"$b = 'single ''q'''\n"
     b"$c = @\"\n"
     b"here \"doc\" $var\n"
     b"\"@\n"
     b"$d = @'\n"
     b"literal here\n"
     b"'@\n"
     b"$e = \"unterminated\n"),
    ("powershell", "numbers_and_vars",
     ["-", "-", "-", "-"], "-",
     b"$a = 42\n"
     b"$b = 0x1F\n"
     b"$c = 1.5\n"
     b"$d = 1e10\n"
     b"$e = 1kb 2mb 3gb 4tb\n"
     b"$f = 5l 6y 7s 8n\n"
     b"$g = $env:PATH\n"
     b"$h = 1.5.5\n"
     b"9.x\n"),
    ("powershell", "comments_doc",
     ["-", "-", "-", "synopsis example description", "-", "-"], "-",
     b"# single line\n"
     b"<#\n"
     b"stream comment\n"
     b".SYNOPSIS\n"
     b"Does something.\n"
     b".EXAMPLE\n"
     b"Get-Foo\n"
     b".NOTAKNOWNKEYWORD\n"
     b"#>\n"
     b"#region one\n"
     b"x\n"
     b"#endregion\n"),
    ("powershell", "folding",
     ["if else foreach function", "-", "-", "-"], "fold=1",
     b"function Test-Fold {\n"
     b"  param($a)\n"
     b"  if ($a) {\n"
     b"    $b = 1\n"
     b"  } else {\n"
     b"    $b = 2\n"
     b"  }\n"
     b"  foreach ($i in $a) {\n"
     b"    $b += $i\n"
     b"  }\n"
     b"}\n"
     b"#region block\n"
     b"x\n"
     b"#endregion\n"),
    ("powershell", "folding_comment_stream",
     ["-", "-", "-", "-", "-", "-"], "fold=1;fold.comment=1;fold.compact=1;fold.at.else=1",
     b"<#\n"
     b".SYNOPSIS\n"
     b"  doc comment\n"
     b"#>\n"
     b"function f {\n"
     b"  if ($x)\n"
     b"  {\n"
     b"    1\n"
     b"  }\n"
     b"  else\n"
     b"  {\n"
     b"    2\n"
     b"  }\n"
     b"}\n"),

    # ---- vb ----
    ("vb", "basic",
     ["dim set if then else end sub function as string integer exit for each in next do while loop select case", "-", "-", "-"], "-",
     b"' comment\n"
     b"Dim x As Integer\n"
     b"x = 42\n"
     b"If x > 0 Then\n"
     b"  MsgBox \"positive\"\n"
     b"Else\n"
     b"  MsgBox \"negative\"\n"
     b"End If\n"
     b"For i = 1 To 10\n"
     b"  s = s & i\n"
     b"Next\n"),
    ("vb", "strings_numbers_dates",
     ["dim", "-", "-", "-"], "-",
     b"a = \"double \"\"quoted\"\"\"\n"
     b"b = \"trailing 'single'\n"
     b"c = &H1F\n"
     b"d = &O17\n"
     b"e = &B1010\n"
     b"f = 3.14\n"
     b"g = #1/1/2000#\n"
     b"h = #12:00:00 PM#\n"
     b"i = #123#\n"
     b"j = #511#\n"),
    ("vb", "identifiers_and_types",
     ["rem print", "-", "-", "-"], "-",
     b"Dim x%\n"
     b"Dim s$\n"
     b"Dim o!\n"
     b"Dim d#\n"
     b"print [Weird Name]\n"
     b"rem this is a comment\n"
     b"RemUpper not a comment\n"
     b"r\xc3\xa9sum\xc3\xa9 = 1\n"),
    ("vb", "preprocessor",
     ["if then else end", "-", "-", "-"], "-",
     b"#If VBA7 Then\n"
     b"Declare PtrSafe Sub foo Lib \"bar\"\n"
     b"#Else\n"
     b"Declare Sub foo Lib \"bar\"\n"
     b"#End If\n"
     b"'after\n"),
    ("vb", "folding",
     ["sub function end if then", "-", "-", "-"], "fold=1",
     b"Sub Main()\n"
     b"  If a Then\n"
     b"    b\n"
     b"  End If\n"
     b"End Sub\n"
     b"\n"
     b"Function F(x)\n"
     b"  F = x\n"
     b"End Function\n"),
    ("vb", "multiline_string_prop",
     ["dim", "-", "-", "-"], "lexer.vb.strings.multiline=1",
     b"a = \"first line\n"
     b"second line\"\n"
     b"b = \"ok\"\n"),
    ("vbscript", "basic",
     ["dim set if then else end sub function as string integer exit for each in next do while loop select case", "-", "-", "-"], "-",
     b"' comment\n"
     b"Dim x%\n"
     b"Set r = CreateObject(\"wscript.shell\")\n"
     b"If x > 0 Then\n"
     b"  MsgBox \"pos\"\n"
     b"End If\n"),

    ("toml", "basic",
     ["true false", "-", "-", "-"], "-",
     b"# top comment\n"
     b"title = \"TOML\"\n"
     b"enabled = true\n"
     b"count = 42\n"
     b"pi = 3.14\n"
     b"ratio = 1e6\n"
     b"flag = false\n"
     b"arr = [1, 2, 3]\n"),
    ("toml", "tables",
     ["-", "-", "-", "-"], "-",
     b"[owner]\n"
     b"name = \"Tom\"\n"
     b"[owner.details]\n"
     b"birth = 1979-05-27\n"
     b"[a.b.c]\n"
     b"deep = 1\n"
     b"[[fruit]]\n"
     b"name = \"apple\"\n"
     b"[[fruit]]\n"
     b"name = \"banana\"\n"),
    ("toml", "dotted_keys",
     ["-", "-", "-", "-"], "-",
     b"name = \"Orange\"\n"
     b"physical.color = \"orange\"\n"
     b"physical.shape = \"round\"\n"
     b"site.google.com = \"https://google.com\"\n"),
    ("toml", "quoted_keys",
     ["key with spaces", "-", "-", "-"], "-",
     b"\"key with spaces\" = 1\n"
     b"'literal key' = 2\n"
     b"\"quoted\".bare = 3\n"
     b"bare.\"quoted\" = 4\n"),
    ("toml", "strings",
     ["-", "-", "-", "-"], "-",
     b"a = \"basic\"\n"
     b"b = \"esc \\t \\n \\u00e9 \\U0001F600 \\x41\"\n"
     b"c = 'literal \\n no escape'\n"
     b"d = \"\"\"multi\nline\nbasic\"\"\"\n"
     b"e = '''multi\nline\nliteral'''\n"),
    ("toml", "string_quote_end",
     ["-", "-", "-", "-"], "-",
     b"\"quoted key\" = \"value\"\n"
     b"table = { inner = \"v\" }\n"),
    ("toml", "numbers",
     ["-", "-", "-", "-"], "-",
     b"int1 = +99\n"
     b"int2 = 42\n"
     b"int3 = 0\n"
     b"int4 = -17\n"
     b"hex1 = 0xDEADBEEF\n"
     b"oct1 = 0o755\n"
     b"bin1 = 0b11010110\n"
     b"flt1 = 1.0\n"
     b"flt2 = 6.626e-34\n"
     b"flt3 = 224_617.445_991_228\n"
     b"sep = 1'000\n"),
    ("toml", "datetimes",
     ["-", "-", "-", "-"], "-",
     b"odt1 = 1979-05-27T07:32:00Z\n"
     b"odt2 = 1979-05-27T00:32:00-07:00\n"
     b"odt3 = 1979-05-27T00:32:00.999999-07:00\n"
     b"ldt1 = 1979-05-27T07:32:00\n"
     b"ld1 = 1979-05-27\n"
     b"lt1 = 07:32:00\n"
     b"lt2 = 00:32:00.999999\n"),
    ("toml", "inline_tables",
     ["-", "-", "-", "-"], "-",
     b"name = { first = \"Tom\", last = \"P\" }\n"
     b"point = { x = 1, y = 2 }\n"
     b"nested = { a = { b = { c = 3 } } }\n"),
    ("toml", "keywords",
     ["true false inf nan", "-", "-", "-"], "-",
     b"t = true\n"
     b"f = false\n"
     b"i = inf\n"
     b"n = nan\n"
     b"notakey = 1\n"),
    ("toml", "errors",
     ["-", "-", "-", "-"], "-",
     b"key = value\n"
     b"*bad = line\n"
     b"garbage line\n"
     b"# still a comment\n"
     b"ok = 2\n"),
    ("toml", "stringeol",
     ["-", "-", "-", "-"], "-",
     b"a = \"unterminated\n"
     b"b = 2\n"
     b"c = 'also unterminated\n"
     b"d = 3\n"),
    ("toml", "comment_after_table",
     ["-", "-", "-", "-"], "-",
     b"[table]  # trailing comment\n"
     b"a = 1  # on value\n"
     b"   # indented comment\n"
     b"b = 2\n"),
    ("toml", "folding",
     ["-", "-", "-", "-"], "fold=1",
     b"# comment block\n"
     b"# for owner\n"
     b"[owner]\n"
     b"name = \"Tom\"\n"
     b"[owner.details]\n"
     b"birth = 1979-05-27\n"
     b"[other]\n"
     b"x = 1\n"),
    ("toml", "folding_nested",
     ["-", "-", "-", "-"], "fold=1",
     b"[a]\n"
     b"x = 1\n"
     b"[a.b]\n"
     b"y = 2\n"
     b"[a.b.c]\n"
     b"z = 3\n"
     b"[a]\n"
     b"w = 4\n"),

    ("hypertext", "basic",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "-",
     b"<html>\n"
     b"<body bgcolor=\"#ffffff\">\n"
     b"<p class=intro>Hello <b>world</b> &amp; friends &#65;</p>\n"
     b"<br/>\n"
     b"</body>\n"
     b"</html>\n"),
    ("hypertext", "no_keywords",
     ["-", "-", "-", "-"], "-",
     b"<html>\n"
     b"<body custom=3 x=1>\n"
     b"<div id=main>text</div>\n"
     b"</body>\n"
     b"</html>\n"),
    ("hypertext", "comments",
     ["-", "-", "-", "-"], "-",
     b"<html>\n"
     b"<!-- a normal comment -->\n"
     b"<!-- unterminated comment\n"
     b"<!---> abrupt empty\n"
     b"<!--> empty\n"
     b"<!-- --!> incorrectly closed\n"
     b"</html>\n"),
    ("hypertext", "entities",
     ["-", "-", "-", "-"], "-",
     b"<p>&amp; &lt; &gt; &#x41; &name</p>\n"
     b"<p>&bad&thing; &amp</p>\n"
     b"<p>plain & text</p>\n"),
    ("hypertext", "script_javascript",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "-",
     b"<html><head>\n"
     b"<script type=\"text/javascript\">\n"
     b"function hello(name) {\n"
     b"  // a comment\n"
     b"  var greeting = \"hello \" + name;\n"
     b"  /* block\n"
     b"     comment */\n"
     b"  if (x == 42 && y != 3) { return /ab+c/i; }\n"
     b"  var re = /a[/]b/g;\n"
     b"}\n"
     b"</script>\n"
     b"</head></html>\n"),
    ("hypertext", "script_template_literal",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "-",
     b"<script>\n"
     b"let s = `count ${value + 1} times ${a{b}c} end`;\n"
     b"let t = `plain`;\n"
     b"let u = `esc \\` and \\${x}`;\n"
     b"</script>\n"),
    ("hypertext", "script_vbscript",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "-",
     b"<script language=\"VBScript\">\n"
     b"Sub Hello()\n"
     b"  rem a comment\n"
     b"  Dim msg\n"
     b"  msg = \"hi\"\n"
     b"End Sub\n"
     b"</script>\n"),
    ("hypertext", "script_type_switch",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "-",
     b"<script type=\"text/vbscript\">q = \"vb string\"</script>\n"
     b"<script type=\"application/x-python\">s = 'py'</script>\n"
     b"<script src=\"x.js\" />\n"
     b"<script>alert(1)</script>\n"),
    ("hypertext", "php",
     ["-", "-", "-", PHP_KW, "-"], "-",
     b"<html>\n"
     b"<?php\n"
     b"function add($a, $b = 3) {\n"
     b"  // comment\n"
     b"  # hash comment\n"
     b"  $x = $a + $b;\n"
     b"  echo \"value: $x and {$arr['k']}\";\n"
     b"  return $x;\n"
     b"}\n"
     b"?>\n"
     b"<p><?= htmlspecialchars($title) ?></p>\n"
     b"</html>\n"),
    ("hypertext", "php_heredoc",
     ["-", "-", "-", PHP_KW, "-"], "-",
     b"<?php\n"
     b"$s = <<<EOT\n"
     b"line one $var\n"
     b"line two\n"
     b"EOT;\n"
     b"$t = <<<'RAW'\n"
     b"literal $no\n"
     b"RAW;\n"
     b"?>\n"),
    ("hypertext", "php_numbers",
     ["-", "-", "-", PHP_KW, "-"], "-",
     b"<?php\n"
     b"$a = 42; $b = 0x1F; $c = 0b1010; $d = 0o17;\n"
     b"$e = 1.5e-3; $f = 1_000_000; $g = 010;\n"
     b"$h = 1.; $i = .5; $j = 1e+3; $k = 0xzz;\n"
     b"?>\n"),
    ("hypertext", "asp",
     ["-", "-", "-", "-", "-"], "-",
     b"<html>\n"
     b"<%\n"
     b"Dim x\n"
     b"x = 1\n"
     b"%>\n"
     b"<p><%= name %></p>\n"
     b"<%-- a server side comment --%>\n"
     b"<%@ Language=VBScript %>\n"
     b"</html>\n"),
    ("hypertext", "asp_python",
     ["-", "-", "-", PY_KW, "-"], "asp.default.language=3",
     b"<%\n"
     b"def f(x):\n"
     b"    return x + 1\n"
     b"print(f(2))\n"
     b"%>\n"),
    ("hypertext", "sgml",
     ["-", "-", "-", "-", SGML_KW], "-",
     b"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0//EN\" \"x.dtd\">\n"
     b"<!ELEMENT p - O (#PCDATA) >\n"
     b"<!ENTITY % special \"cd\">\n"
     b"<!ENTITY #x41 bad>\n"
     b"<!ATTLIST table\n"
     b"  -- a comment inside\n"
     b"  width NUMBER -- another --\n"
     b">\n"
     b"<!BADWORD bad>\n"),
    ("hypertext", "sgml_block",
     ["-", "-", "-", "-", SGML_KW], "-",
     b"<!DOCTYPE doc [\n"
     b"<!ELEMENT doc (p+)>\n"
     b"<!ELEMENT p (#PCDATA)>\n"
     b"]>\n"
     b"<doc><p>x</p></doc>\n"),
    ("hypertext", "cdata",
     ["-", "-", "-", "-", "-"], "-",
     b"<xml>\n"
     b"<![CDATA[\n"
     b"if (a < b && c > d) { \"not markup\"; }\n"
     b"]]>\n"
     b"</xml>\n"),
    ("hypertext", "custom_elements",
     [HTML_KW, "-", "-", "-"], "-",
     b"<my-element attr=1></my-element>\n"
     b"<uppercase>nope</uppercase>\n"
     b"<a-b-c>dashes</a-b-c>\n"
     b"<x>x</x>\n"),
    ("hypertext", "tagend_and_other",
     [HTML_KW, "-", "-", "-"], "-",
     b"<img src = 'a.png' width=100/>\n"
     b"<input type=checkbox checked>\n"
     b"<a href=\"/x?y=1&z=2\">link</a>\n"),
    ("hypertext", "case_sensitive_tags",
     [HTML_KW, "-", "-", "-"], "html.tags.case.sensitive=1",
     b"<DIV class=x>Mixed</DIV>\n"
     b"<div>lower</div>\n"
     b"<Div>capital</Div>\n"),
    ("hypertext", "mako",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "lexer.html.mako=1",
     b"<html>\n"
     b"<%page args=\"x\"/>\n"
     b"% if x:\n"
     b"<p>${x}</p>\n"
     b"% endif\n"
     b"<%block>\n"
     b"  body\n"
     b"</%block>\n"
     b"</html>\n"),
    ("hypertext", "django",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "lexer.html.django=1",
     b"<html>\n"
     b"{% if items %}\n"
     b"<li>{{ item.name }}</li>\n"
     b"{% else %}\n"
     b"{# a comment #}\n"
     b"{% endif %}\n"
     b"</html>\n"),
    ("hypertext", "xml_instruction_html",
     ["-", "-", "-", "-", "-"], "-",
     b"<?xml version=\"1.0\"?>\n"
     b"<html><body>x</body></html>\n"
     b"<?php echo 1; ?>\n"
     b"<? bad ?>\n"),
    ("hypertext", "folding",
     [HTML_KW, JS_KW, VB_KW, PY_KW], "fold=1;fold.html=1",
     b"<html>\n"
     b"<head>\n"
     b"<title>t</title>\n"
     b"</head>\n"
     b"<body>\n"
     b"<div>\n"
     b"<span>s</span>\n"
     b"</div>\n"
     b"<br/>\n"
     b"<input type=text>\n"
     b"</body>\n"
     b"</html>\n"),
    ("hypertext", "folding_compact",
     [HTML_KW, "-", "-", "-"], "fold=1;fold.html=1;fold.compact=1",
     b"<div>\n"
     b"</div>\n"
     b"\n"
     b"<p>\n"
     b"text\n"
     b"</p>\n"),
    ("hypertext", "folding_script",
     [HTML_KW, JS_KW, "-", "-"], "fold=1;fold.html=1;fold.hypertext.comment=1",
     b"<html><body>\n"
     b"<script>\n"
     b"function f() {\n"
     b"  if (a) {\n"
     b"    b();\n"
     b"  }\n"
     b"  /* a folded\n"
     b"     comment */\n"
     b"}\n"
     b"</script>\n"
     b"</body></html>\n"),
    ("hypertext", "folding_heredoc",
     ["-", "-", "-", PHP_KW, "-"], "fold=1;fold.html=1;fold.hypertext.heredoc=1",
     b"<div>\n"
     b"<?php\n"
     b"$s = <<<EOT\n"
     b"text\n"
     b"more text\n"
     b"EOT;\n"
     b"?>\n"
     b"</div>\n"),
    ("xml", "basic",
     [HTML_KW, "-", "-", "-"], "-",
     b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
     b"<root xmlns=\"urn:x\">\n"
     b"  <child attr=\"1\">text</child>\n"
     b"  <!-- comment -->\n"
     b"  <empty/>\n"
     b"</root>\n"),
    ("xml", "processing_instruction",
     ["-", "-", "-", "-", "-"], "-",
     b"<?xml-stylesheet type=\"text/xsl\" href=\"s.xsl\"?>\n"
     b"<doc>\n"
     b"<?php echo 'x'; ?>\n"
     b"<?whatever attr?>\n"
     b"</doc>\n"),
    ("xml", "cdata",
     ["-", "-", "-", "-", "-"], "-",
     b"<doc>\n"
     b"<![CDATA[x < y & z]]>\n"
     b"</doc>\n"),
    ("xml", "sgml_dtd",
     ["-", "-", "-", "-", SGML_KW], "-",
     b"<!DOCTYPE root [\n"
     b"<!ELEMENT root (a|b)*>\n"
     b"]>\n"
     b"<root/>\n"),
    ("xml", "folding",
     [HTML_KW, "-", "-", "-"], "fold=1;fold.html=1",
     b"<root>\n"
     b"<a>\n"
     b"<b>x</b>\n"
     b"</a>\n"
     b"<c/>\n"
     b"</root>\n"),
    ("phpscript", "basic",
     ["-", "-", "-", PHP_KW, "-"], "-",
     b"<?php\n"
     b"$x = 1;\n"
     b"function f($a) {\n"
     b"  return $a * 2;\n"
     b"}\n"
     b"echo f($x);\n"),
    ("phpscript", "continue_default",
     ["-", "-", "-", PHP_KW, "-"], "-",
     b"$a = 3;\n"
     b"$b = \"str\";\n"
     b"if ($a) {\n"
     b"  echo $b;\n"
     b"}\n"),

    ("perl", "basic",
     [PERL_KW, "-", "-", "-"], "-",
     b"#!/usr/bin/perl\n"
     b"use strict;\n"
     b"use warnings;\n"
     b"\n"
     b"my $count = 0;\n"
     b"my @items = (1, 2, 3);\n"
     b"my %hash = (a => 1, b => 2);\n"
     b"foreach my $item (@items) {\n"
     b"    $count += $item;\n"
     b"}\n"
     b"print \"count: $count\\n\";\n"
     b"print $hash{a}, \"\\n\";\n"
     b"if ($count > 5) {\n"
     b"    print \"big\\n\";\n"
     b"} elsif ($count == 5) {\n"
     b"    print \"five\\n\";\n"
     b"} else {\n"
     b"    print \"small\\n\";\n"
     b"}\n"
     b"my $ref = \\@items;\n"
     b"$ref->[0] = 9;\n"
     b"local *SYM = *other;\n"
     b"$obj->method(1, 2);\n"
     b"Foo::Bar::baz();\n"),
    ("perl", "strings",
     ["-", "-", "-", "-"], "-",
     b"my $a = \"simple\";\n"
     b"my $b = \"inter $x and ${y} plus @{[1]} done\";\n"
     b"my $c = 'single \\\\';\n"
     b"my $d = `back \\\\` tick`;\n"
     b"my $e = \"tab\\tnewline\\n\";\n"
     b"my $f = \"unterminated\n"
     b"my $g = \"escaped \\\" quote\";\n"
     b"print \"$1 $_ $#argv\\n\";\n"),
    ("perl", "q_operators",
     ["-", "-", "-", "-"], "-",
     b"my $s1 = q(single);\n"
     b"my $s2 = qq(double $x);\n"
     b"my $s3 = qx(command);\n"
     b"my @l = qw(one two three);\n"
     b"my $r = qr/pattern/;\n"
     b"my $m = m{brace};\n"
     b"my $m2 = m/slash/;\n"
     b"my $m3 = m(paren);\n"
     b"my $m4 = m<angle>;\n"
     b"my $s4 = s/old/new/g;\n"
     b"my $s5 = s{old}{new};\n"
     b"my $s6 = s(old)(new);\n"
     b"my $s7 = tr/a-z/A-Z/;\n"
     b"my $s8 = y{a}{b};\n"
     b"my $s9 = q#hash delim#;\n"
     b"my $nested = qr{a{b}c};\n"
     b"my $esc = qq{a\\}b};\n"),
    ("perl", "regex_disambiguation",
     [PERL_KW, "-", "-", "-"], "-",
     b"if (/pattern/) { }\n"
     b"while (<STDIN>) { }\n"
     b"split /,/;\n"
     b"$x = $a / $b;\n"
     b"$y = $a//;\n"
     b"$z = 10 / 2; # division\n"
     b"@a = (1) / 2;\n"
     b"foo() / 2;\n"
     b"${x} / 2;\n"
     b"@{x} / 2;\n"
     b"%h / 2;\n"
     b"sub { } / 2;\n"
     b"$x++ / 2;\n"
     b"$x-- / 2;\n"
     b"a => /x/;\n"
     b"{word} / 2;\n"),
    ("perl", "numbers",
     ["-", "-", "-", "-"], "-",
     b"my $a = 42;\n"
     b"my $b = 0x1F;\n"
     b"my $c = 0b1010;\n"
     b"my $d = 0177;\n"
     b"my $e = 0199;\n"
     b"my $f = 0102;\n"
     b"my $g = 1.5;\n"
     b"my $h = 1.5e10;\n"
     b"my $i = 1_000_000;\n"
     b"my $j = 65.2.3;\n"
     b"my $k = v65.66.67;\n"
     b"my $l = 127.0.0.1;\n"
     b"my $m = 0x1p4;\n"
     b"my $n = 3.14159;\n"
     b"my $o = 1e;\n"
     b"my $p = 10.;\n"),
    ("perl", "heredoc",
     ["-", "-", "-", "-"], "-",
     b"my $a = <<EOF;\n"
     b"line one\n"
     b"line $interp two\n"
     b"EOF\n"
     b"my $b = <<\"QT\";\n"
     b"quoted $interp\n"
     b"QT\n"
     b"my $c = <<'RAW';\n"
     b"no $interp here\n"
     b"RAW\n"
     b"my $d = <<`CMD`;\n"
     b"command output\n"
     b"CMD\n"
     b"my $e = <<~INDENT;\n"
     b"    indented line\n"
     b"    INDENT\n"
     b"my $f = 1 << 2;\n"
     b"my $g = $x << 3;\n"),
    ("perl", "pod",
     ["-", "-", "-", "-"], "-",
     b"my $code = 1;\n"
     b"\n"
     b"=head1 NAME\n"
     b"\n"
     b"Sample - a sample module\n"
     b"\n"
     b"=head2 Details\n"
     b"\n"
     b"    verbatim paragraph\n"
     b"        indented more\n"
     b"\n"
     b"Regular POD text\n"
     b"spans lines\n"
     b"\n"
     b"=cut\n"
     b"\n"
     b"my $after = 2;\n"),
    ("perl", "format",
     ["-", "-", "-", "-"], "-",
     b"format STDOUT =\n"
     b"@<<<<<<   @||||||   @>>>>>>\n"
     b"$a,       $b,       $c\n"
     b".\n"
     b"write;\n"
     b"format TOP =\n"
     b"Page @<<\n"
     b"$page\n"
     b".\n"),
    ("perl", "sub_prototype",
     [PERL_KW, "-", "-", "-"], "-",
     b"sub plain { }\n"
     b"sub withproto ($$) { }\n"
     b"sub withname proto (\\@) { }\n"
     b"sub abc::pqr :const :prototype($$) { }\n"
     b"sub method_like :attribute { }\n"
     b"my $x = sort {$a <=> $b} @list;\n"),
    ("perl", "datasection",
     ["-", "-", "-", "-"], "-",
     b"print \"code here\";\n"
     b"__END__\n"
     b"This is no longer code\n"
     b"=head1 even pod here\n"),
    ("perl", "special_vars",
     ["-", "-", "-", "-"], "-",
     b"print $_;\n"
     b"print $0 $1 $2 $10;\n"
     b"print $^A $^W;\n"
     b"print @+ @-;\n"
     b"print $#array;\n"
     b"print ${var};\n"
     b"print @{[map { $_ } 1..3]};\n"
     b"print $! $@ $< $> $( $);;\n"
     b"print $$ $; $, $. $/ $:;\n"
     b"print $\\\\ $` $' $\";\n"),
    ("perl", "operators",
     [PERL_KW, "-", "-", "-"], "-",
     b"my @s = sort { $a <=> $b } @list;\n"
     b"if (-f $file && -d $dir) { }\n"
     b"if (-e $path) { }\n"
     b"$x = ** 2;\n"
     b"$x *= 2;\n"
     b"$x .= \"s\";\n"
     b"$x x= 3;\n"
     b"$y = $x ** 2;\n"
     b"<STDIN>;\n"
     b"<>;\n"
     b"<=>;\n"
     b"<<>>;\n"
     b"*glob = \\*other;\n"
     b"*sym = *old;\n"
     b"%hash2 = %hash;\n"
     b"$a = $b ? $c : $d;\n"
     b".. .. .\n"),
    ("perl", "folding_braces",
     [PERL_KW, "-", "-", "-"], "fold=1",
     b"sub f {\n"
     b"    if (1) {\n"
     b"        return 2;\n"
     b"    }\n"
     b"    my @a = qw(\n"
     b"        x\n"
     b"        y\n"
     b"    );\n"
     b"}\n"
     b"# { fold marker\n"
     b"# } end\n"),
    ("perl", "folding_pod_package",
     [PERL_KW, "-", "-", "-"], "fold=1;fold.perl.pod=1;fold.perl.package=1",
     b"#!/usr/bin/perl\n"
     b"=head1 TOP\n"
     b"\n"
     b"=head2 Sub\n"
     b"\n"
     b"=cut\n"
     b"\n"
     b"package My::Module;\n"
     b"\n"
     b"sub x {\n"
     b"    1;\n"
     b"}\n"
     b"\n"
     b"package Other;\n"
     b"1;\n"),
    ("perl", "folding_comment_explicit",
     [PERL_KW, "-", "-", "-"], "fold=1;fold.perl.comment.explicit=1",
     b"my $a = 1;\n"
     b"# {\n"
     b"my $b = 2;\n"
     b"# }\n"
     b"my $c = 3;\n"),
    ("perl", "interpolation",
     ["-", "-", "-", "-"], "-",
     b"print \"a $var b\";\n"
     b"print \"c ${var}d\";\n"
     b"print \"e $hash{k}f\";\n"
     b"print \"g $arr[0]h\";\n"
     b"print \"i $#j\";\n"
     b"print \"k @$l m\";\n"
     b"print \"n @+ o\";\n"
     b"print \"p $^F q\";\n"
     b"print \"r ${\\$x} s\";\n"
     b"print \"t \\$escaped u\";\n"
     b"print \"v @{[sort @a]} w\";\n"),
    ("rust", "basic",
     [RUST_KW1, RUST_KW2, RUST_KW3, "-"], "-",
     b"fn main() {\n"
     b"    let x: i32 = 42;\n"
     b"    let s = \"hello\";\n"
     b"    let c = 'a';\n"
     b"    if x > 0 {\n"
     b"        println!(\"{}\", x);\n"
     b"    } else {\n"
     b"        return;\n"
     b"    }\n"
     b"}\n"
     b"struct Point { x: f64, y: f64 }\n"
     b"impl Point {\n"
     b"    fn new() -> Self { Self { x: 0.0, y: 0.0 } }\n"
     b"}\n"
     b"let v: Vec<u8> = vec![1, 2, 3];\n"
     b"let r = &v[0];\n"
     b"a < b && c > d || e == f;\n"
     b"x >>= 2; y <<= 1;\n"
     b"let t = 1..2;\n"
     b"let u = 1...;\n"
     b"loop { break; }\n"
     b"'static\n"
     b"'a\n"),
    ("rust", "numbers",
     ["-", "-", "-", "-"], "-",
     b"let a = 42;\n"
     b"let b = 0x1F;\n"
     b"let c = 0b1010;\n"
     b"let d = 0o17;\n"
     b"let e = 1.5;\n"
     b"let f = 1.5e10;\n"
     b"let g = 1.5E-3;\n"
     b"let h = 42u8;\n"
     b"let i = 42i64;\n"
     b"let j = 42usize;\n"
     b"let k = 42u128;\n"
     b"let l = 1.5f32;\n"
     b"let m = 1.5f64;\n"
     b"let n = 1_000_000;\n"
     b"let o = 0x_11;\n"
     b"let p = 1.foo();\n"
     b"let q = 1..2;\n"
     b"let r = 3.;\n"
     b"let s = 2.3.4;\n"
     b"let t = 0x1p4;\n"),
    ("rust", "strings",
     ["-", "-", "-", "-"], "-",
     b"let a = \"simple\";\n"
     b"let b = \"esc \\\\ \\\" \\n \\r \\t \\0 \\x41 \\u{1F600} \\u1234\";\n"
     b"let c = \"unterminated\n"
     b"let d = \"line\n"
     b"continuation\\\"\n"
     b"     still\";\n"
     b"let e = \"bad \\xZZ escape\";\n"
     b"let f = \"bad \\u{} escape\";\n"
     b"let g = b\"byte\";\n"
     b"let h = b\"\\xff\";\n"
     b"let i = \"multi\n"
     b"line \\n ok\";\n"),
    ("rust", "raw_strings",
     ["-", "-", "-", "-"], "-",
     b"let a = r\"raw\";\n"
     b"let b = r\"with \" quote\";\n"
     b"let c = r#\"hash \" quote\"#;\n"
     b"let d = r##\"two \"# hashes\"##;\n"
     b"let e = r#\"unterminated;\n"
     b"let f = br\"byte raw\";\n"
     b"let g = br#\"byte raw hash\"#;\n"
     b"let h = r\"bad\"x;\n"
     b"let i = c\"c string\";\n"
     b"let j = cr#\"c raw\"#;\n"),
    ("rust", "comments",
     ["-", "-", "-", "-"], "-",
     b"// line comment\n"
     b"/// doc line comment\n"
     b"//! inner doc comment\n"
     b"/* block */\n"
     b"/** doc block */\n"
     b"/*! inner doc */\n"
     b"/* nested /* inner */ outer */\n"
     b"/* unterminated\n"
     b"let x = 1; // after\n"),
    ("rust", "lifetimes_chars",
     ["-", "-", "-", "-"], "-",
     b"fn f<'a>(x: &'a str) {}\n"
     b"let c = 'x';\n"
     b"let d = '\\\\n';\n"
     b"let e = '\\u{1F600}';\n"
     b"let f = '\\x41';\n"
     b"let g = b'x';\n"
     b"let h = '\\'';\n"
     b"let i = 'unterminated\n"
     b"let j = b'\\u{1}';\n"
     b"struct S<'a> { x: &'a str }\n"),
    ("rust", "macros_idents",
     [RUST_KW1, RUST_KW2, RUST_KW3, "-"], "-",
     b"println!(\"x\");\n"
     b"vec![1];\n"
     b"assert_eq!(1, 1);\n"
     b"r#async.fn();\n"
     b"r#crate;\n"
     b"r#self;\n"
     b"r#Self;\n"
     b"r#fn;\n"
     b"ident;\n"
     b"r#type x;\n"),
    ("rust", "fold_braces",
     [RUST_KW1, "-", "-", "-"], "fold=1",
     b"fn main() {\n"
     b"    if x {\n"
     b"        a();\n"
     b"    } else {\n"
     b"        b();\n"
     b"    }\n"
     b"}\n"
     b"// {\n"
     b"// }\n"
     b"/* block\n"
     b"   comment */\n"),
    ("rust", "fold_explicit",
     [RUST_KW1, "-", "-", "-"],
     "fold=1;fold.comment=1;fold.rust.explicit.start=//{;fold.rust.explicit.end=//}",
     b"fn a() {\n"
     b"    //{\n"
     b"    let x = 1;\n"
     b"    //}\n"
     b"}\n"),
    ("rust", "fold_compact",
     [RUST_KW1, "-", "-", "-"], "fold=1;fold.compact=1",
     b"fn a() {\n"
     b"}\n"
     b"\n"
     b"fn b() {\n"
     b"    x();\n"
     b"}\n"),
    ("rust", "shebang",
     ["-", "-", "-", "-"], "-",
     b"#!/usr/bin/env rust-script\n"
     b"fn main() {}\n"),

    # --- Ruby (SCLEX_RUBY) ---
    ("ruby", "basic",
     [RUBY_KW, "-", "-", "-"], "-",
     b"# A Ruby example\n"
     b"class Point\n"
     b"  attr_accessor :x, :y\n"
     b"\n"
     b"  def initialize(x, y)\n"
     b"    @x = x\n"
     b"    @y = y\n"
     b"  end\n"
     b"\n"
     b"  def to_s\n"
     b"    \"(#{@x}, #{@y})\"\n"
     b"  end\n"
     b"end\n"
     b"\n"
     b"module Geometry\n"
     b"  ORIGIN = Point.new(0, 0)\n"
     b"end\n"
     b"\n"
     b"p = Point.new(3, 4)\n"
     b"puts p.to_s if p.x > 0\n"
     b"x = p ? p.x : 0\n"
     b"total = 0\n"
     b"(1..10).each do |i|\n"
     b"  total += i\n"
     b"end\n"
     b"puts \"total: #{total}\" unless total == 0\n"),
    ("ruby", "strings_percent",
     [RUBY_KW, "-", "-", "-"], "-",
     b"a = 'single \\\' quoted'\n"
     b"b = \"double \\\" escaped\"\n"
     b"c = %q(single #{not_interpolated})\n"
     b"d = %Q(double #{interpolated})\n"
     b"e = %w[one two three]\n"
     b"f = %W[#{interp} words]\n"
     b"g = %i[sym1 sym2]\n"
     b"h = %I[#{interp} sym]\n"
     b"i = %s(no_interp)\n"
     b"j = `ls -l #{dir}`\n"
     b"k = %r|^/usr/local$|\n"
     b"l = %{braces}\n"
     b"m = %*stars*\n"
     b"n = \"nested #{\"deep #{deeper}\"} done\"\n"
     b"o = \"ivar #@x and gvar #$g and #@@@@@c\"\n"),
    ("ruby", "regex_and_division",
     [RUBY_KW, "-", "-", "-"], "-",
     b"s1 = /simple/\n"
     b"s2 = /with\\d+ flags/imx\n"
     b"s3 = if x then /after_keyword/ end\n"
     b"s4 = a / b / c\n"
     b"s5 = arr[0] / 2\n"
     b"s6 = f(x) / 4\n"
     b"s7 = 10 / 5\n"
     b"s8 = x /y/\n"
     b"line =~ /pattern #{var}/\n"
     b"gsub!(/\\s+/, ' ')\n"
     b"m = /#{'a#{b}c'}/ =~ s\n"
     b"# comment inside regex /still/\n"
     b"r = /a#not_a_comment b/\n"
     b"q = /#{x ? y : z}/\n"),
    ("ruby", "heredocs",
     [RUBY_KW, "-", "-", "-"], "-",
     b"text = <<EOS\n"
     b"plain here doc #{interp}\n"
     b"EOS\n"
     b"raw = <<'QEOS'\n"
     b"no #{interp} here\n"
     b"QEOS\n"
     b"cmd = <<`SHELL`\n"
     b"echo #{$HOME}\n"
     b"SHELL\n"
     b"indented = <<-IND\n"
     b"  indented target\n"
     b"  IND\n"
     b"squiggly = <<~TILDE\n"
     b"    content\n"
     b"    TILDE\n"
     b"shift = 1 << 2\n"
     b"x = a << b\n"
     b"puts <<A, <<B\n"
     b"first\n"
     b"A\n"
     b"second\n"
     b"B\n"),
    ("ruby", "qmarks_and_globals",
     [RUBY_KW, "-", "-", "-"], "-",
     b"q1 = ?a\n"
     b"q2 = ?\\n\n"
     b"q3 = ?\\C-x\n"
     b"q4 = ?\\M-a\n"
     b"q5 = ?\\s\n"
     b"tern = flag ? one : two\n"
     b"g1 = $stdout.puts \"x\"\n"
     b"g2 = $:\n"
     b"g3 = $0\n"
     b"g4 = $-w\n"
     b"g5 = $_\n"
     b"iv = @instance\n"
     b"cv = @@class_var\n"
     b"syms = [:one, :two, :+, :[], :<=>, :[], :'quoted']\n"
     b"hash = { key: 'v', :'quoted key' => 2 }\n"
     b"m(:arg, :+)\n"),
    ("ruby", "pod_and_data",
     [RUBY_KW, "-", "-", "-"], "-",
     b"=begin\n"
     b"This is POD documentation.\n"
     b"=end\n"
     b"x = 1\n"
     b"=begin multi\n"
     b"more POD with =end on its own line follows\n"
     b"   =end\n"
     b"y = 2\n"
     b"z = 3\n"
     b"__END__\n"
     b"data section ignored\n"
     b"more data\n"),
    ("ruby", "folding",
     [RUBY_KW, "-", "-", "-"], "fold=1;fold.compact=1",
     b"class Outer\n"
     b"  def method_a\n"
     b"    if cond\n"
     b"      work\n"
     b"    end\n"
     b"  end\n"
     b"\n"
     b"  def endless_method = compute\n"
     b"\n"
     b"  def setter=(value)\n"
     b"    @value = value\n"
     b"  end\n"
     b"\n"
     b"  block = lambda { |x| x * 2 }\n"
     b"\n"
     b"  words = %w[a b c]\n"
     b"\n"
     b"  def write\n"
     b"    io = <<DATA\n"
     b"heredoc body\n"
     b"DATA\n"
     b"  end\n"
     b"end\n"),
    ("ada", "basic",
     [ADA_KW, "-", "-", "-"], "-",
     b"-- A package body example\n"
     b"package body Geometry is\n"
     b"\n"
     b"   type Point is record\n"
     b"      X : Float := 0.0;\n"
     b"      Y : Float := 0.0;\n"
     b"   end record;\n"
     b"\n"
     b"   procedure Move (P : in out Point; Dx, Dy : Float) is\n"
     b"   begin\n"
     b"      P.X := P.X + Dx;\n"
     b"      P.Y := P.Y + Dy;\n"
     b"   exception\n"
     b"      when Constraint_Error =>\n"
     b"         null;\n"
     b"   end Move;\n"
     b"\n"
     b"   function Distance (A, B : Point) return Float is\n"
     b"   begin\n"
     b"      return Sqrt ((A.X - B.X) ** 2 + (A.Y - B.Y) ** 2);\n"
     b"   end Distance;\n"
     b"\n"
     b"<<Origin_Check>>\n"
     b"   declare\n"
     b"      Origin : constant Point := (0.0, 0.0);\n"
     b"   begin\n"
     b"      if Distance (Origin, Origin) > 0.0 then\n"
     b"         goto Origin_Check;\n"
     b"      end if;\n"
     b"   end;\n"
     b"end Geometry;\n"),
    ("ada", "numbers_and_literals",
     [ADA_KW, "-", "-", "-"], "-",
     b"   A : constant Integer := 16#1F_E0#;\n"
     b"   B : constant Float := 2.5E+10;\n"
     b"   C : constant Float := 1_000.5e-2;\n"
     b"   D : constant Integer := 10;\n"
     b"   E : constant Float := 2#1010.11#E4;\n"
     b"   F : constant Integer := 1_2_3;\n"
     b"   G : constant Float := 1..2;\n"
     b"   H : constant Float := 1..0.5;\n"
     b"   I : constant Integer := 16#FF#;\n"
     b"   J : constant Integer := 2#1_0#;\n"
     b"   K : Character := 'x';\n"
     b"   L : Character := 'a' & 'b';\n"
     b"   M : String := \"Hello, Ada!\";\n"
     b"   N : String := \"unterminated...\n"
     b"   O : String := \"esc\"aped\";\n"
     b"   Attr : Integer := P'Length;\n"
     b"   T : Character := ' ';\n"),
    ("ada", "illegal_identifiers",
     [ADA_KW, "-", "-", "-"], "-",
     b"   Valid_Name : Integer;\n"
     b"   Invalid__Name : Integer;\n"
     b"   _Leading_Underscore : Integer;\n"
     b"   Trailing_Underscore_ : Integer;\n"
     b"   Mixed2_Case : Integer;\n"
     b"   If : Integer;\n"
     b"   <<bad label>>\n"
     b"   <<ok_label>>\n"
     b"   -- comment\n"),
    ("ada", "apostrophe_states",
     [ADA_KW, "-", "-", "-"], "-",
     b"procedure Demo is\n"
     b"begin\n"
     b"   if X > 0 then\n"
     b"      null;\n"
     b"   end if;\n"
     b"   -- 'if after apostrophe starts attribute again\n"
     b"   C := 'if';\n"
     b"   A := V'Access;\n"
     b"end Demo;\n"),
    ("r", "basic",
     [R_KW, R_KW2, R_KW3, "-"], "-",
     b"# A linear model session\n"
     b"model <- lm(y ~ x + z, data = df)\n"
     b"\n"
     b"if (is.na(x)) {\n"
     b"  x <- 0x1Fp2\n"
     b"} else {\n"
     b"  x <- 1.5e-3L\n"
     b"}\n"
     b"\n"
     b"repeat {\n"
     b"  break\n"
     b"}\n"
     b"\n"
     b"count <- 42i\n"
     b"label <- .Call.graphics\n"
     b"sparse <- .diag2dense\n"
     b"plain_identifier.1_x <- NA_character_\n"
     b"... <- function(dots) dots\n"
     b"..1 <- 3\n"
     b"hex <- 0xABCDEF\n"
     b"totally_keyword <- for\n"
     b"\n"),

    ("r", "strings",
     [R_KW, "-", "-", "-"], "-",
     b"bt <- `backtick name`\n"
     b"bt2 <- `with \\. escape`\n"
     b"s1 <- \"double quoted with \\n escape\"\n"
     b"s2 <- 'single quoted \\' too'\n"
     b"s3 <- \"multiline\n"
     b"continues here\"\n"
     b"n1 <- \"unterminated...\n"
     b"after <- 1\n"
     b"e1 <- \"a\\tb\\u00e9c\"\n"
     b"e2 <- \"x\\101y\\U0001F600z\"\n"
     b"e3 <- \"brace \\u{1F600} end\"\n"
     b"e4 <- \"eof escape \\\"\n"),

    ("r", "strings_escapes_prop",
     [R_KW, "-", "-", "-"], "lexer.r.escape.sequence=1",
     b"s1 <- \"double quoted with \\n escape\"\n"
     b"s2 <- 'single \\653 octal'\n"
     b"s3 <- \"hex \\x41 oct \\102 uni \\u00e9 big \\U0001F600\"\n"
     b"s4 <- \"brace \\u{41}{42}\"\n"
     b"s5 <- 'bad \\q stays escape-coloured'\n"
     b"s6 <- \"eol then \\\"\n"
     b"tail <- \"after\"\n"),

    ("r", "infix",
     [R_KW, "-", "-", "-"], "-",
     b"a <- matrix(1:6, 2)\n"
     b"b <- a %*% t(a)\n"
     b"c <- a %o% b\n"
     b"neg <- a %/% b %% c\n"
     b"broken <- a %*\n"
     b"t(a)\n"
     b"still_broken <- a %%\n"
     b"\n"),

    ("r", "rawstrings",
     [R_KW, "-", "-", "-"], "-",
     b"r1 <- r\"(raw (with) parens)\"\n"
     b"r2 <- r'--[single \"dash\"]--'\n"
     b"r3 <- r--{{brace \dashes}}--\n"
     b"r4 <- r\"(multiline\n"
     b"continues)\"\n"
     b"err1 <- r\"(no terminator\n"
     b"next_line <- 1\n"
     b"err2 <- r\"(not a raw string at all)\"\n"),

    ("r", "unicode_identifiers",
     [R_KW, "-", "-", "-"], "-",
     b"\xc3\xa9l\xc3\xa9ment <- 1\n"
     b"\xce\xb1 <- 3.14\n"
     b"\xe4\xb8\xad\xe6\x96\x87\xe5\x8f\x98\xe9\x87\x8f <- \xce\xb1 * 2\n"
     b"mixed\.\xc3\xa9id <- TRUE\n"
     b"plain <- 0\n"),

    ("r", "folding",
     [R_KW, "-", "-", "-"], "fold=1;fold.compact=1;fold.at.else=1",
     b"f <- function(x) {\n"
     b"  if (x > 0) {\n"
     b"    y <- x\n"
     b"  } else {\n"
     b"    y <- -x\n"
     b"  }\n"
     b"  for (i in 1:10) {\n"
     b"    y <- y + i\n"
     b"  }\n"
     b"  y\n"
     b"}\n"
     b"\n"
     b"g <- function() {\n"
     b"\n"
     b"}\n"
     b"\n"),
    ("ps", "basic",
     [PS_KW1, PS_KW2, PS_KW3, PS_KW4], "-",
     b"%!PS-Adobe-3.0\n"
     b"/square { dup mul } def\n"
     b"5 square = \n"
     b"x y moveto 100 200 lineto stroke\n"
     b"gsave currentdict begin showpage end grestore\n"
     b"mydict 3 dict def mydict /key val put\n"
     b"setpagedevice setsmoothness .setsafe\n"
     b"onlykw2 currentcolortransfer\n"
     b"onlykw4 .stringbreak\n"
     b"notakeyword plainname\n"
     b"[ 1 2 3 ] aload pop\n"
     b"<< /Type /Page >>\n"
     b"/lit //immeval\n"
     b"\n"),

    ("ps", "numbers",
     [PS_KW1, "-", "-", "-"], "-",
     b"3.14 -2.5 +.5 .5 1e10 1E-5 1e+3\n"
     b"16#FF 2#1010 36#ZZ 8#177\n"
     b"37#8 1#0 0#1\n"
     b"1..2 12 123a 4.5.6\n"
     b"2e 3E+ 1e 10exp\n"
     b"9 0\n"),

    ("ps", "dsc_comments",
     [PS_KW1, "-", "-", "-"], "-",
     b"%!PS-Adobe-3.0\n"
     b"%%Pages: 1 2\n"
     b"%%Creator: Some Tool\n"
     b"%%+ a continuation value\n"
     b"%%BeginProlog\n"
     b"/ep { end } bind def\n"
     b"%%EndProlog\n"
     b"% a plain comment\n"
     b"%%Trailer\n"
     b"%%EOF\n"),

    ("ps", "text_and_strings",
     [PS_KW1, "-", "-", "-"], "-",
     b"(hello world) print\n"
     b"(nested (inner) parens) show\n"
     b"(escaped \\) paren) show\n"
     b"(multi\n"
     b"line (with\n"
     b"deeper) text) length\n"
     b"<48656C6C6F> print\n"
     b"<48 65 6C 6C 6F>\n"
     b"<48G6 bad>\n"
     b"<~85@#string~> print\n"
     b"<~with bad char~>\n"
     b"stray > here\n"
     b"stray ) there\n"
     b"tail <4865\n"),

    ("ps", "folding",
     [PS_KW1, "-", "-", "-"], "fold=1;fold.compact=1;fold.at.else=1",
     b"/draw {\n"
     b"  newpath\n"
     b"  0 0 moveto\n"
     b"  { 1 0 rlineto } repeat\n"
     b"  closepath stroke\n"
     b"} def\n"
     b"\n"
     b"gsave {\n"
     b"  {\n"
     b"    x\n"
     b"  } {\n"
     b"    y\n"
     b"  } ifelse\n"
     b"} grestore\n"
     b"\n"),

    ("ps", "level_prop",
     [PS_KW1, PS_KW2, PS_KW3, PS_KW4], "ps.level=1",
     b"begin setsmoothness currentcolortransfer .stringbreak plainname\n"),

    ("ps", "level0_prop",
     [PS_KW1, PS_KW2, PS_KW3, PS_KW4], "ps.level=0",
     b"begin setsmoothness currentcolortransfer .stringbreak plainname\n"),
    ("tex", "basic",
     [TEX_KW1, "-", "-", "-"], "-",
     b"\\documentclass{article}\n"
     b"\\begin{document}\n"
     b"Hello \\em world, math $x^2$ and \\frac{1}{2}.\n"
     b"\\section{One}\\label{sec:one}\n"
     b"% a comment line stays here\n"
     b"text [optional] (#1) <ang> \"quoted\"\n"
     b"\\newif\\iffoo\n"
     b"\\iffoo bar \\fi\n"
     b"\\ifnum 1<2 x\\fi\n"
     b"\\unknowncmd falls back\n"
     b"\\, \\: \\; \\% special tokens\n"
     b"\\^^^L caret notation\n"
     b"\\end{document}\n"),

    ("tex", "interface_nl",
     [TEX_KW1, TEX_KW2, "-", "-"], "-",
     b"% interface=nl\n"
     b"\\hoofdstuk{Titel}\n"
     b"\\inwerp tekst\n"
     b"\\chapter stays text\n"
     b"\\def{zelfde}\n"),

    ("tex", "interface_en",
     [TEX_KW1, "-", TEX_KW3, "-"], "-",
     b"% interface=en\n"
     b"\\chapter{Title}\n"
     b"\\section{Sub}\n"
     b"\\hoofdstuk stays text\n"),

    ("tex", "interface_all",
     [TEX_KW1, "-", "-", "-"], "-",
     b"% interface=all\n"
     b"\\anythingatall {goes}\n"
     b"\\section{ok}\n"),

    ("tex", "interface_latex",
     [TEX_KW1, "-", "-", "-"], "-",
     b"% interface=latex\n"
     b"\\anythingatall {goes}\n"
     b"\\section{ok}\n"),

    # Interface-detection boundary: the reference reads the first
    # line into a 1,024-byte buffer (lineBuffer[1024]) and searches it
    # for the interface marker; the marker beyond byte 1,022 is cut
    # off, so the reference keeps the default interface (and styles the
    # document with the wrong keyword set). The short-marker fixtures
    # above pin the detected behaviour; this one pins the miss.
    ("tex", "interface_boundary",
     [TEX_KW1, TEX_KW2, "-", "-"], "-",
     b"%" + b"p" * 1_100 + b" interface=nl\n"
     b"\\hoofdstuk{Titel}\n"
     b"\\section{Sub}\n"),

    ("tex", "auto_if_off",
     [TEX_KW1, "-", "-", "-"], "lexer.tex.auto.if=0",
     b"\\newif\\iffoo\n"
     b"\\iffoo bar \\fi\n"
     b"\\ifnum 1<2 x\\fi\n"),

    ("tex", "comment_process",
     [TEX_KW1, "-", "-", "-"], "lexer.tex.comment.process=1",
     b"\\section{A} % trailing \\em comment\n"
     b"% whole line \\section comment\n"
     b"text\n"),

    ("tex", "folding",
     [TEX_KW1, "-", "-", "-"], "fold=1;fold.compact=1;fold.comment=1",
     b"\\documentclass{article}\n"
     b"\\begin{document}\n"
     b"\\chapter{One}\n"
     b"text here\n"
     b"\\section{Sub}\n"
     b"more text\n"
     b"% a comment run\n"
     b"% more comment\n"
     b"\\end{document}\n"
     b"%%--{{\n"
     b"\\input{something}\n"
     b"%%}}--\n"
     b"\\[\n"
     b"display math\n"
     b"\\]\n"),
    ("smalltalk", "basic",
     [ST_KW, "-", "-", "-"], "-",
     b"| rectangle surface area |\n"
     b"rectangle := 4 @ 5.\n"
     b"surface := rectangle * 2.\n"
     b"self drawSurface: surface.\n"
     b"^ area ifTrue: [self update] ifFalse: [nil]\n"
     b"Transcript show: 'Hello'; cr.\n"
     b"#symbol and #'quoted symbol' and #+\n"
     b"$a $A $1\n"
     b"2r1010 16#FF 3r-21\n"
     b"1.5 1.5e3 2r1.01e2 3s14 10s7\n"
     b"-42 -3.14\n"
     b"super initialize. super method.\n"
     b"Object subclass: #Rectangle\n"
     b"smalltalkObject := nil.\n"
     b"flag := true.\n"
     b"x := y := 0.\n"
     b"a := b + 3 * 2 - 1 // 4 \\ 2\n"),

    ("smalltalk", "comments_and_strings",
     [ST_KW, "-", "-", "-"], "-",
     b"\"a plain comment\" self\n"
     b"\"multi\n"
     b"line comment\" 1\n"
     b"'a string' 'with ''doubled'' quotes'\n"
     b"'multi\n"
     b"line string' 2\n"
     b"weird \"# comment in string\" after\n"),

    ("smalltalk", "init_comment_resume",
     [ST_KW, "-", "-", "-"], "-",
     b"before := 1.\n"
     b"resume inside \"comment\" after\n"),
    ("nsis", "basic",
     [NSIS_INSTRE1, NSIS_INSTRE2, NSIS_TYPE1, "-"], "-",
     b"; A basic installer script\n"
     b"Name \"My Application\"\n"
     b"OutFile \"installer.exe\"\n"
     b"InstallDir $PROGRAMFILES\\MyApp\n\n"
     b"Section \"Main\" SEC01\n"
     b"  SetOutPath $INSTDIR\n"
     b"  File /oname=app.exe bin\\app.exe\n"
     b"  WriteRegStr HKLM \"Software\\MyApp\" \"Version\" \"1.0\"\n"
     b"SectionEnd\n\n"
     b"Function CustomPage\n"
     b"  MessageBox MB_OK|MB_ICONINFORMATION \"Done\" IDOK\n"
     b"FunctionEnd\n\n"
     b"!macro MyMacro param\n"
     b"  DetailPrint \"${param}\"\n"
     b"!macroend\n\n"
     b"!insertmacro MyMacro \"value\"\n"
     b"Var MYVAR\n"
     b"ReadRegStr $0 HKCU Software\\MyApp Path\n"
     b"# number check\n"
     b"IntOp $1 $0 + 42\n"),

    ("nsis", "strings_and_vars",
     [NSIS_INSTRE1, NSIS_INSTRE2, "-", "-"], "-",
     b"DetailPrint \"$INSTDIR and $WINDIR\"\n"
     b"DetailPrint \"user $MYVAR here\"\n"
     b"DetailPrint \"${MYMACROARG} tail\"\n"
     b"DetailPrint \"escaped $\\\" quote and $\\n newline\"\n"
     b"CreateFont $Font \"Segoe UI\" 9\n"
     b"`back quoted $INSTDIR string`\n"
     b"'right quoted $0 string'\n"
     b"DetailPrint \"unterminated $INSTDIR\n"
     b"DetailPrint \"line continues \\\n"
     b"  next line $1\"\n"),

    ("nsis", "comments",
     [NSIS_INSTRE1, "-", "-", "-"], "-",
     b"; line comment with Section word inside\n"
     b"# another comment\n"
     b"DetailPrint \"x\" ; trailing comment\n"
     b"DetailPrint \"y\" # trailing hash\n"
     b"/* block comment\n"
     b"   spanning lines\n"
     b"*/\n"
     b"DetailPrint \"after\" ; comment with \\ continuation\n"
     b"  continued plain\n"),

    ("nsis", "props_ignorecase_uservars",
     [NSIS_INSTRE1, "-", "-", "-"], "nsis.ignorecase=1;nsis.uservars=1",
     b"section \"lower case section\"\n"
     b"  detailprint $mycustomvar\n"
     b"sectionEnd\n"),

    ("nsis", "folding",
     [NSIS_INSTRE1, "-", "-", "-"], "fold=1;fold.at.else=1;nsis.foldutilcmd=1",
     b"Section \"One\"\n"
     b"  DetailPrint \"a\"\n"
     b"SectionEnd\n\n"
     b"!if ${FLAG}\n"
     b"  !ifdef INNER\n"
     b"    DetailPrint \"b\"\n"
     b"  !endif\n"
     b"!else\n"
     b"  DetailPrint \"c\"\n"
     b"!endif\n\n"
     b"Function Foo\n"
     b"  DetailPrint \"d\"\n"
     b"FunctionEnd\n\n"
     b"PageEx components\n"
     b"  PageCallbacks \"\"\n"
     b"PageExEnd\n"),

    ("nsis", "folding_no_util",
     [NSIS_INSTRE1, "-", "-", "-"], "fold=1;nsis.foldutilcmd=0",
     b"!if ${FLAG}\n"
     b"  DetailPrint \"x\"\n"
     b"!endif\n"
     b"Section \"S\"\n"
     b"  DetailPrint \"y\"\n"
     b"SectionEnd\n"),
    ("inno", "basic",
     [INNO_SECTIONS, INNO_KEYWORDS, INNO_PARAMETERS, INNO_PREPROC], "-",
     b"; Script generated by the Inno Setup Script Wizard.\n"
     b"[Setup]\n"
     b"AppName=My Program\n"
     b"AppVersion=1.5\n"
     b"DefaultDirName={pf}\\My Program\n"
     b"OutputBaseFilename=setup\n"
     b"Compression=zip\n"
     b"[Files]\n"
     b"Source: \"BIN\\app.exe\"; DestDir: \"{app}\"; Flags: ignoreversion\n"
     b"Source: \"docs\\readme.txt\"; DestName: \"README.TXT\"\n"
     b"[Icons]\n"
     b"Name: \"{group}\\My Program\"; Filename: \"{app}\\app.exe\"\n"
     b"[Run]\n"
     b"Filename: \"{app}\\app.exe\"; Parameters: \"/x\"\n"
     b"[UninstallDelete]\n"
     b"Type: files; Name: \"{app}\\temp.dat\"\n"
     b"#define MyVar \"value\"\n"
     b"#include \"file.iss\"\n"
     b"#pragma option -v\n"
     b"[CustomMessages]\n"
     b"SetupWindowTitle=Setup - %1\n"),

    ("inno", "code_section",
     [INNO_SECTIONS, "-", "-", INNO_PASCAL], "-",
     b"[Code]\n"
     b"var Page: TInputFileWizardPage;\n"
     b"\n"
     b"procedure InitializeWizard;\n"
     b"begin\n"
     b"  { a pascal comment }\n"
     b"  Page := CreateInputFilePage(wpInstall);\n"
     b"end;\n"
     b"\n"
     b"function NextButtonClick(CurPageID: Integer): Boolean;\n"
     b"begin\n"
     b"  Result := True; // trailing comment\n"
     b"  if Result then begin\n"
     b"    (* another\n"
     b"       pascal comment *)\n"
     b"  end;\n"
     b"end;\n"
     b"[Setup]\n"
     b"AppName=ReturnToSetup\n"),

    ("inno", "strings_and_expansions",
     [INNO_SECTIONS, INNO_KEYWORDS, "-", "-"], "-",
     b"AppName=\"quoted \"{inline}\" string\"\n"
     b"DefaultDirName={code:DirName|'x'}\n"
     b"AppVerName={#MySetupName} v1.0\n"
     b"unterminated \"string here\n"
     b"AppName=trailing {expansion\n"
     b"[Messages]\n"
     b"CannotContinue=\"quoted in messages {noexpansion}\"\n"),

    ("inno", "folding",
     [INNO_SECTIONS, "-", "-", "-"], "-",
     b"[Setup]\n"
     b"AppName=A\n"
     b"\n"
     b"[Files]\n"
     b"Source: a; DestDir: b\n"
     b"\n"
     b"[Icons]\n"
     b"Name: x\n"
     b"[Run]\n"
     b"Filename: y\n"),
    ("erlang", "basic",
     [ERL_KW, ERL_BIFS, ERL_PREPROC, ERL_MODATT], "-",
     b"-module(sample).\n"
     b"-export([start/0, run/1]).\n"
     b"-import(lists, [map/2]).\n"
     b"\n"
     b"start() ->\n"
     b"    Pid = spawn(fun() -> loop() end),\n"
     b"    register(worker, Pid),\n"
     b"    case is_atom(worker) of\n"
     b"        true -> ok;\n"
     b"        false -> exit(bad_registration)\n"
     b"    end.\n"
     b"\n"
     b"loop() ->\n"
     b"    receive\n"
     b"        {From, Message} ->\n"
     b"            Reply = list_to_atom(Message),\n"
     b"            From ! {self(), Reply},\n"
     b"            loop();\n"
     b"        stop ->\n"
     b"            ok\n"
     b"    end.\n"
     b"\n"
     b"-ifdef(DEBUG).\n"
     b"-define(LOG(X), io:format(\"~p~n\", [X])).\n"
     b"-endif.\n"),

    # Word-buffer boundary: the reference truncates collected words at
    # 100 bytes (char cur[100], LexErlang.cxx); this document's
    # identifiers exceed it, pinning the observable behaviour.
    ("erlang", "word_buffer_boundary",
     [ERL_KW, ERL_BIFS, ERL_PREPROC, ERL_MODATT], "-",
     b"module(longword).\n"
     b"\n"
     b"f() ->\n"
     b"    " + b"V" * 120 + b" = 1,\n"
     b"    case " + b"V" * 120 + b" of\n"
     b"        1 -> ok;\n"
     b"        _ -> {error, " + b"V" * 120 + b"}\n"
     b"    end.\n"
     b"\n"
     b"    " + b"A" * 103 + b"ok = 2.\n"),

    ("erlang", "atoms_nodes_records_macros",
     [ERL_KW, "-", "-", "-"], "-",
     b"plain_atom and 'quoted atom' here\n"
     b"node1@host and 'quoted node'@host.com\n"
     b"#record.field and #rec{a = 1}\n"
     b"#'quoted record'.x\n"
     b"?MACRO and ?'quoted macro' and ?UNDEFINED\n"
     b"module:function(1, 2)\n"
     b"erlang:abs(-5)\n"
     b"plainfn(1) / div_fn(2)\n"
     b"AVariable = lowercase_atom\n"
     b"_Underscore = 3\n"),

    ("erlang", "numbers",
     [ERL_KW, "-", "-", "-"], "-",
     b"A = 42.\n"
     b"B = -17.\n"
     b"C = 16#FF.\n"
     b"D = 2#1010.\n"
     b"E = 36#ZZ.\n"
     b"F = 3.14.\n"
     b"G = -0.5.\n"
     b"H = 1.0e-3.\n"
     b"I = 10E+2.\n"
     b"J = 1.5e3.\n"
     b"K = 8#777.\n"
     b"L = 1.\n"
     b"M = 1..\n"),

    ("erlang", "comments",
     [ERL_KW, ERL_DOC, ERL_DOCMACRO, "-"], "-",
     b"% plain comment\n"
     b"%% function level comment\n"
     b"%%% module level comment\n"
     b"%%%% four level stays module\n"
     b"%% @doc This is the documentation.\n"
     b"%% @spec run(list()) -> atom()\n"
     b"%%% @doc{module level doc}\n"
     b"late % this has text before it\n"
     b"% trailing @doc stays plain\n"),

    ("erlang", "strings_chars_operators",
     [ERL_KW, "-", "-", "-"], "-",
     b"S = \"a string with \\\"escape\\\" inside\",\n"
     b"C = $a,\n"
     b"N = $\\n,\n"
     b"T = \"unterminated...\n"
     b"Op = 1 + 2 / 3 * 4.\n"
     b"End = a.\n"
     b"Dot = b.\n"),

    ("erlang", "folding",
     [ERL_KW, "-", "-", "-"], "fold=1",
     b"case X of\n"
     b"    1 ->\n"
     b"        receive\n"
     b"            A ->\n"
     b"                if\n"
     b"                    A > 0 ->\n"
     b"                        fun() -> ok end();\n"
     b"                    true ->\n"
     b"                        fun Big() -> ok end()\n"
     b"                end\n"
     b"        end;\n"
     b"    2 ->\n"
     b"        query\n"
     b"            ok\n"
     b"        end\n"
     b"end.\n"),
    ("COBOL", "basic",
     [COBOL_A_KW, COBOL_B_KW, COBOL_EXT_KW, "-"], "-",
     b" IDENTIFICATION DIVISION.\n"
     b" PROGRAM-ID. HELLO-WORLD.\n"
     b" PROCEDURE DIVISION.\n"
     b"     DISPLAY 'Hello world'.\n"
     b"     MOVE 25 TO WS-NUMBER.\n"
     b"     STOP RUN.\n"),

    ("COBOL", "comments_and_strings",
     [COBOL_A_KW, COBOL_B_KW, "-", "-"], "-",
     b"000000* fixed-form comment\n"
     b"      * another fixed comment\n"
     b"      / page eject comment\n"
     b"       inline *> after text\n"
     b'       DISPLAY "quoted string".\n'
     b"       DISPLAY 'literal'.\n"
     b"       MOVE \"unterminated\n"
     b"       CONTINUE.\n"),

    ("COBOL", "containment_folding",
     [COBOL_A_KW, COBOL_B_KW, "-", "-"], "fold=1;fold.compact=1",
     b" IDENTIFICATION DIVISION.\n"
     b" PROGRAM-ID. SAMPLE.\n"
     b" ENVIRONMENT DIVISION.\n"
     b" CONFIGURATION SECTION.\n"
     b" DATA DIVISION.\n"
     b" WORKING-STORAGE SECTION.\n"
     b" 01 WS-COUNT PIC 9(4)V99.\n"
     b" PROCEDURE DIVISION.\n"
     b" MAIN-PARA.\n"
     b"      PERFORM INIT-PARA\n"
     b"      STOP RUN.\n"
     b" INIT-PARA.\n"
     b"      MOVE ZERO TO WS-COUNT.\n"),
    ("verilog", "basic",
     [VLOG_KW1, VLOG_KW2, "-", VLOG_KW5], "-",
     b"module counter #(\n"
     b"  parameter WIDTH = 8\n"
     b") (\n"
     b"  input wire clk,\n"
     b"  input wire rst_n,\n"
     b"  output reg [WIDTH-1:0] count,\n"
     b"  inout io_pad\n"
     b");\n"
     b"\n"
     b"  always @(posedge clk or negedge rst_n) begin\n"
     b"    if (!rst_n)\n"
     b"      count <= 8'h00;\n"
     b"    else\n"
     b"      count <= count + 1'b1;\n"
     b"  end\n"
     b"\n"
     b"  // a comment line\n"
     b"  /* block\n"
     b"     comment */\n"
     b"  //! bang comment\n"
     b"  $display(\"value %d\", count);\n"
     b"  wire \\escaped.name = clk & rst_n;\n"
     b"  task automatic run;\n"
     b"    int unsigned i;\n"
     b"  endtask\n"
     b"endmodule\n"),

    ("verilog", "preprocessor",
     [VLOG_KW1, "-", "-", "-"], "lexer.verilog.track.preprocessor=1",
     b"`define WIDTH 16\n"
     b"`ifdef WIDTH\n"
     b"  wire [WIDTH-1:0] bus;\n"
     b"`else\n"
     b"  wire [7:0] bus;\n"
     b"`endif\n"
     b"`ifndef MISSING\n"
     b"  wire ok;\n"
     b"`endif\n"
     b"`define DATA_MEM 'DEPTH 4\n"
     b"`undef WIDTH\n"
     b"`define addr(name) name + 1\n"
     b"`undefineall\n"
     b"wire tail;\n"),

    ("verilog", "ports_and_update",
     [VLOG_KW1, "-", "-", "-"],
     "lexer.verilog.portstyling=1;lexer.verilog.update.preprocessor=1;lexer.verilog.track.preprocessor=1",
     b"module m(input a, output b, inout c);\n"
     b"  input d;\n"
     b"  output e;\n"
     b"  .port_connect(x),\n"
     b"  .other(y);\n"
     b"`define FLAG\n"
     b"`ifdef FLAG\n"
     b"  wire gated;\n"
     b"`endif\n"
     b"endmodule\n"),

    ("verilog", "strings_and_numbers",
     [VLOG_KW1, "-", "-", "-"], "-",
     b"a = \"simple\";\n"
     b"b = \"with \\\"esc\\\" and \\\\ here\";\n"
     b"c = \"unterminated line\n"
     b"next = 2;\n"
     b"h1 = 8'hAB;\n"
     b"h2 = 'hFF;\n"
     b"d1 = 42;\n"
     b"d2 = 4'd10;\n"
     b"r1 = 2.5;\n"
     b"r2 = .5;\n"
     b"r3 = 1.2e-3;\n"
     b"q1 = 8'b0101?;\n"),

    ("verilog", "folding",
     [VLOG_KW1, "-", "-", "-"], "fold=1;fold.comment=1;fold.compact=1;fold.at.else=1;fold.preprocessor=1;fold.preprocessor.else=1",
     b"module top;\n"
     b"  always_comb begin\n"
     b"    case (sel)\n"
     b"      2'b00: out = a;\n"
     b"      2'b01: out = b;\n"
     b"      default: out = 0;\n"
     b"    endcase\n"
     b"  end\n"
     b"  // comment fold\n"
     b"  // more comment\n"
     b"  function automatic f;\n"
     b"    fork\n"
     b"      wait (ready);\n"
     b"    join\n"
     b"  endfunction\n"
     b"  typedef class c;\n"
     b"  class c;\n"
     b"  endclass\n"
     b"`ifdef GATE\n"
     b"  wire g;\n"
     b"`else\n"
     b"  wire u;\n"
     b"`endif\n"
     b"endmodule\n"),
    ("gap", "basic",
     [GAP_KW1, GAP_KW2, "-", "-"], "-",
     b"# GAP session example\n"
     b"myfunc := function(n)\n"
     b"  local total, i;\n"
     b"  total := 0;\n"
     b"  for i in [1..n] do\n"
     b"    if i mod 2 = 0 then\n"
     b"      total := total + i;\n"
     b"    fi;\n"
     b"  od;\n"
     b"  return total;\n"
     b"end;\n"
     b"\n"
     b"repeat\n"
     b"  n := n - 1;\n"
     b"until n = 0;\n"
     b"\n"
     b"str := \"a \\\"quoted\\\" string\";\n"
     b"ch := 'x';\n"
     b"unterminated := \"oops\n"
     b"number := 123;\n"
     b"ident := _ok$var~;\n"
     b"AddGroup := ABSENCE;\n"
     b"op := (1 + 2 * 3 ^ 4) - [1, 2]{3};\n"),

    ("gap", "folding",
     [GAP_KW1, "-", "-", "-"], "fold=1",
     b"function big(n)\n"
     b"  if n > 0 then\n"
     b"    do\n"
     b"      n := n - 1;\n"
     b"    od;\n"
     b"  fi;\n"
     b"  return n;\n"
     b"end;\n"
     b"\n"
     b"repeat\n"
     b"  x := 1;\n"
     b"until true;\n"),
    ("SML", "basic",
     [SML_KW, SML_KW2, SML_KW3, "-"], "-",
     b"(* a comment (* with nesting *) still inside *)\n"
     b"val x : int = 42;\n"
     b"fun fold f acc lst =\n"
     b"  case lst of\n"
     b"    [] => acc\n"
     b"  | h :: t => fold f (f (h, acc)) t;\n"
     b"datatype shape = Circle of real | Square of real;\n"
     b"#1 line directive\n"
     b"`tagged value\n"
     b"#\"a\" char literal\n"
     b"if x > 0 then 0wx10 else ~1;\n"
     b"16xFF;\n"
     b"1.5e3;\n"
     b"val ls = map (fn x => x + 1) [1, 2, 3];\n"
     b"val s = \"a \\\"quoted\\\" string\";\n"
     b"val op+ = Int.+;\n"
     b"Abs :: Bool :: nil;\n"),

    ("SML", "comments_and_magic",
     [SML_KW, "-", "-", "-"], "lexer.caml.magic=1",
     b"(* normal comment *)\n"
     b"(*@c magic comment level *)\n"
     b"(* nested (* one *) (* two *) *)\n"
     b"(* unterminated (* ...\n"
     b"val after = 1;\n"),

    ("metapost", "basic",
     [MP_KW_METAPOST, MP_KW_METAFUN, "-", "-"], "-",
     b"% a metapost figure\n"
     b"beginfig(1);\n"
     b"  z0 = (0,0);\n"
     b"  draw z0--(30,40)..(60,0) withpen pensquare scaled 2;\n"
     b"  label(btex $E=mc^2$ etex, (0,10));\n"
     b"  verbatimtex \\begin{document} etex;\n"
     b"  path p; p := fullcircle scaled 20;\n"
     b"endfig;\n"
     b"end.\n"
     b"% trailing comment\n"),

    # Interface-detection boundary: the same 1,024-byte first-line
    # buffer as the tex lexer; the marker beyond byte 1,022 is cut off.
    # A late `interface=metafun` is the observable one: the miss keeps
    # interface 1 (the secondary list is the primary), the hit selects
    # the second keyword list, so `loadmodule` flips between plain text
    # and the metafun keyword style. (`interface=none` is also pinned:
    # the none path was a port panic, fixed against the oracle.)
    ("metapost", "interface_boundary",
     [MP_KW_METAPOST, MP_KW_METAFUN, "-", "-"], "-",
     b"%" + b"p" * 1_100 + b" interface=metafun\n"
     b"def f = 3; enddef;\n"
     b"loadmodule report;\n"
     b"end\n"),

    ("metapost", "interface_none",
     [MP_KW_METAPOST, MP_KW_METAFUN, "-", "-"], "-",
     b"% interface=none\n"
     b"def g = 4; enddef;\n"
     b"loadmodule report;\n"),

    ("metapost", "folding",
     [MP_KW_METAPOST, "-", "begingroup", "endgroup"], "fold=1;fold.compact=1",
     b"begingroup\n"
     b"  save x;\n"
     b"  x := 1;\n"
     b"  begingroup\n"
     b"    y := 2;\n"
     b"  endgroup\n"
     b"endgroup\n"),













    ("vhdl", "basic",
     [VHDL_KW1, VHDL_KW2, VHDL_KW3, VHDL_KW4, VHDL_KW5, VHDL_KW6, "-"], "-",
     b"-- Standard entity with architecture\n"
     b"library ieee;\n"
     b"use ieee.std_logic_1164.all;\n"
     b"\n"
     b"entity Counter is\n"
     b"  generic (WIDTH : integer := 8);\n"
     b"  port (clk : in std_logic;\n"
     b"        rst : in std_logic;\n"
     b"        count : out integer);\n"
     b"end Counter;\n"
     b"\n"
     b"architecture rtl of Counter is\n"
     b"  signal internal : integer range 0 to 255 := 0;\n"
     b"\n"
     b"  function increment (value : integer) return integer is\n"
     b"  begin\n"
     b"    return (value + 1) mod 256;\n"
     b"  end function;\n"
     b"\n"
     b"begin  -- rtl\n"
     b"\n"
     b"  process (clk, rst)\n"
     b"  begin\n"
     b"    if rst = '1' then\n"
     b"      internal <= 0;\n"
     b"    elsif rising_edge(clk) then\n"
     b"      internal <= increment(internal);\n"
     b"    end if;\n"
     b"  end process;\n"
     b"\n"
     b"  count <= internal'High downto 0;\n"
     b"end architecture rtl;\n"),
    ("vhdl", "strings_and_comments",
     [VHDL_KW1, VHDL_KW2, VHDL_KW3, VHDL_KW4, VHDL_KW5, VHDL_KW6, "-"], "-",
     b"-- normal comment\n"
     b"--! bang comment\n"
     b"a <= \"double \" inside\";\n"
     b"b <= \"unterminated...\n"
     b"c <= 'x';\n"
     b"d <= identifier'('y');\n"
     b"e <= v'High;\n"
     b"f <= \\extended_id\\ + 1;\n"
     b"/* block comment\n"
     b"   spanning lines */\n"
     b"g <= 16#FF#;\n"
     b"h <= 2#1010#;\n"
     b"i <= 1.5e-9;\n"),
    ("vhdl", "folding",
     [VHDL_KW1, VHDL_KW2, VHDL_KW3, VHDL_KW4, VHDL_KW5, VHDL_KW6, "-"], "fold=1;fold.compact=1",
     b"entity Top is\n"
     b"end Top;\n"
     b"\n"
     b"architecture a of Top is\n"
     b"  component Sub\n"
     b"  end component;\n"
     b"begin\n"
     b"  process (a)\n"
     b"  begin\n"
     b"    if a = '0' then\n"
     b"      b <= c;\n"
     b"    else\n"
     b"      b <= d;\n"
     b"    end if;\n"
     b"  end process;\n"
     b"  -- comment block\n"
     b"  -- more comment\n"
     b"end architecture;\n"),

    ("matlab", "basic",
     [MATLAB_KW, "-", "-", "-"], "-",
     b"% Script demonstrating Matlab constructs\n"
     b"function result = compute(x, y)\n"
     b"% inline comment\n"
     b"result = x + y * 2;\n"
     b"str = 'single quoted';\n"
     b"str2 = 'it''s escaped';\n"
     b"dbl = \"double quoted\";\n"
     b"t = x';\n"
     b"m = [1 2 3; 4 5 6];\n"
     b"if x > 0\n"
     b"    disp('positive')\n"
     b"elseif x < 0\n"
     b"    disp('negative')\n"
     b"else\n"
     b"    disp('zero')\n"
     b"end\n"
     b"for i = 1:10\n"
     b"    s = s + i;\n"
     b"end\n"
     b"while s < 100\n"
     b"    s = s + 1;\n"
     b"end\n"
     b"cmd = ['a' num2str(3.14e-5)];\n"
     b"!echo hello\n"
     b"x = 0x1A + 2i;\n"),
    ("matlab", "block_comments_and_arguments",
     [MATLAB_KW, "-", "-", "-"], "-",
     b"%{\n"
     b"Block comment start\n"
     b"%{ nested block %}\n"
     b"still in outer\n"
     b"%}\n"
     b"function f(x)\n"
     b"    arguments\n"
     b"        x (1,1) double {mustBePositive} = 1\n"
     b"    end\n"
     b"    disp(x)\n"
     b"end\n"
     b"classdef MyClass\n"
     b"    properties\n"
     b"        value\n"
     b"    end\n"
     b"    methods\n"
     b"        function obj = MyClass(v)\n"
     b"            obj.value = v;\n"
     b"        end\n"
     b"    end\n"
     b"end\n"),
    ("matlab", "folding",
     [MATLAB_KW, "-", "-", "-"], "fold=1;fold.compact=1",
     b"function main()\n"
     b"%{\n"
     b"block comment\n"
     b"%}\n"
     b"for i = 1:3\n"
     b"    if i > 1\n"
     b"        disp(i)\n"
     b"    end\n"
     b"end\n"
     b"try\n"
     b"    risky();\n"
     b"catch\n"
     b"    disp('caught');\n"
     b"end\n"),
    ("octave", "basic",
     [OCTAVE_KW, "-", "-", "-"], "-",
     b"# Octave comment\n"
     b"% also a comment\n"
     b"x = \"double with \\n escape\";\n"
     b"y = 'single';\n"
     b"!ls -la\n"
     b"if x\n"
     b"  disp(y);\n"
     b"endif\n"),

    ("forth", "basic",
     [FORTH_CONTROL, FORTH_KEYWORD, FORTH_DEFWORD, FORTH_PREWORD1, FORTH_PREWORD2, FORTH_STRING, "-"], "-",
     b"\\ line comment\n"
     b"( multiline comment\n"
     b"  continues ) 2DUP 2DROP\n"
     b": GCD ( n n -- n )\n"
     b"  BEGIN OVER MOD DUP 0=\n"
     b"  IF DROP SWAP DROP\n"
     b"  ELSE SWAP ROT THEN ;\n"
     b"VARIABLE counter\n"
     b"10 counter !\n"
     b".( hello ) CR\n"
     b"S\" text\" TYPE\n"
     b"$1F %1010 3.14 -5 .\n"
     b"CHAR A POSTPONE DUP\n"
     b"{ locale words }\n"
     b"REQUIRE filename\n"
     b":NONAME .\" ;\n"),

    ("lisp", "basic",
     [LISP_KW1, LISP_KW2, "-", "-"], "-",
     LISP_TEXT),
    ("lisp", "folding",
     [LISP_KW1, LISP_KW2, "-", "-"], "fold=1",
     b"(defun outer (x)\n"
     b"  (let ((a 1))\n"
     b"    (+ a x)))\n"
     b"(defun empty ()\n"
     b"  nil)\n"
     b"; tail comment\n"
     b"[1 2 {3}]\n"),

    ("tcl", "basic",
     [TCL_KW1, TCL_KW2, TCL_KW3, TCL_KW4, TCL_KW5, "-", "-"], "-",
     b"# demo script\n"
     b"set x 10\n"
     b"puts \"value is $x\"\n"
     b"set name [format %s item]\n"
     b"foreach i {a b c} {\n"
     b"    puts $i\n"
     b"}\n"
     b"if {$x > 5} {\n"
     b"    incr x -1\n"
     b"} else {\n"
     b"    set x 0\n"
     b"}\n"
     b"proc add {a b} {\n"
     b"    return [expr {$a + $b}]\n"
     b"}\n"
     b"set ${scoped}brace\n"
     b"set v($key) value\n"
     b"set cmd -flag\n"
     b"#~ block comment start\n"
     b"still comment\n"
     b"# comment box continuation\n"
     b"# more box\n"
     b"set h 0x1F\n"
     b"puts [list $x $name $h]\n"),
    ("tcl", "folding",
     [TCL_KW1, TCL_KW2, TCL_KW3, TCL_KW4, TCL_KW5, "-", "-"], "fold=1;fold.compact=1",
     b"proc outer {a} {\n"
     b"    if {$a > 0} {\n"
     b"        while {$a > 0} {\n"
     b"            incr a -1\n"
     b"        }\n"
     b"    }\n"
     b"    # box comment\n"
     b"    # continued\n"
     b"    return $a\n"
     b"}\n"),

    ("cmake", "basic",
     [CMAKE_KW1, CMAKE_KW2, "-", "-"], "-",
     b"# A comment\n"
     b"cmake_minimum_required(VERSION 3.10)\n"
     b"project(MyProject)\n"
     b"set(SOURCES a.cpp b.cpp)\n"
     b"add_executable(app ${SOURCES})\n"
     b"target_link_libraries(app PRIVATE ${CMAKE_THREAD_LIBS_INIT})\n"
     b"set_property(TARGET app PROPERTY OUTPUT_NAME \"my app\")\n"
     b"42\n"
     b"if(WIN32)\n"
     b"  message(STATUS \"Windows\")\n"
     b"endif()\n"),
    ("cmake", "strings",
     ["-", "-", "-", "-"], "-",
     b"set(A \"double ${VAR} quoted\")\n"
     b"set(B 'single ${VAR} quoted')\n"
     b"set(C `back ${VAR} tick`)\n"
     b"set(D \"line1 \\\n"
     b"  line2\")\n"
     b"set(E \"escape \\\" inside\")\n"
     b"set(F \"${CMAKE_CURRENT_SOURCE_DIR}/x\")\n"
     b"set(G \"unterminated\n"
     b"set(H \"escaped \\${VAR} stays\")\n"),
    ("cmake", "keywords",
     [CMAKE_KW1, CMAKE_KW2, "-", "-"], "-",
     b"macro(MY_MACRO arg)\n"
     b"endmacro()\n"
     b"foreach(f ${SOURCES})\n"
     b"endforeach()\n"
     b"while(CONDITION)\n"
     b"endwhile()\n"
     b"function(FN)\n"
     b"endfunction()\n"
     b"if(A AND B)\n"
     b"elseif(C)\n"
     b"else()\n"
     b"endif()\n"
     b"unknown_command()\n"
     b"VERSION\n"),
    ("cmake", "variables",
     ["-", "-", "-", "-"], "-",
     b"set(${VAR_NAME} 1)\n"
     b"set(${X})\n"
     b"$CACHE{VAR}\n"
     b"set(x $ENV{PATH})\n"
     b"set(y ${LONG_VARIABLE_NAME_THAT_EXISTS})\n"
     b"plain_word\n"
     b"a.b.c\n"),
    ("cmake", "comments",
     ["-", "-", "-", "-"], "-",
     b"# simple comment\n"
     b"set(A 1) # trailing comment\n"
     b"# multiline \\\n"
     b"continued comment\n"
     b"#\"quoted\" inside\n"
     b"set(B 2)\n"),
    ("cmake", "folding",
     [CMAKE_KW1, "-", "-", "-"], "fold=1",
     b"if(A)\n"
     b"  message(\"a\")\n"
     b"else()\n"
     b"  message(\"b\")\n"
     b"endif()\n"
     b"foreach(x LIST)\n"
     b"  macro(M)\n"
     b"  endmacro()\n"
     b"endforeach()\n"
     b"while(C)\n"
     b"endwhile()\n"),
    ("cmake", "fold_at_else",
     [CMAKE_KW1, "-", "-", "-"], "fold=1;fold.at.else=1",
     b"if(A)\n"
     b"  a()\n"
     b"else()\n"
     b"  b()\n"
     b"endif()\n"),
    ("asn1", "basic",
     [ASN1_KW, ASN1_ATTR, ASN1_DESC, ASN1_TYPES], "-",
     b"Module-Example DEFINITIONS ::= BEGIN\n"
     b"\n"
     b"-- a line comment\n"
     b"\n"
     b"my-oid OBJECT IDENTIFIER ::= { iso org dod 1 2 840 113553 }\n"
     b"\n"
     b"MyType ::= SEQUENCE {\n"
     b"    fieldOne INTEGER,\n"
     b"    fieldTwo \"a string value\",\n"
     b"    fieldThree BOOLEAN\n"
     b"}\n"
     b"\n"
     b"myTrap TRAP-TYPE ::= 12\n"
     b"\n"
     b"another-trap TRAP-TYPE ::= 45\n"
     b"\n"
     b"a-number ::= 42\n"
     b"plainidentifier\n"
     b"123 456\n"
     b"END\n"),

    ("blitzbasic", "basic",
     [BLITZ_KW, "-", "-", "-"], "-",
     b"; BlitzBasic demo\n"
     b"Graphics 640, 480\n"
     b".label\n"
     b"Local a = 10\n"
     b"Print \"hello \" + a\n"
     b"'not a comment in blitz (only ;)\n"
     b"If a > 5 Then\n"
     b"  a = a - 1\n"
     b"EndIf\n"
     b"Function Add(x, y)\n"
     b"  Return x + y\n"
     b"End Function\n"
     b"Type point\n"
     b"  Field x\n"
     b"End Type\n"
     b";{ explicit fold\n"
     b"a = 1\n"
     b";}\n"),

    ("purebasic", "basic",
     [PURE_KW, PURE_PP, "-", "-"], "-",
     b"; PureBasic demo\n"
     b"CompilerIf #PB_Compiler_Debugger\n"
     b"  Debug \"debug build\"\n"
     b"CompilerEndIf\n"
     b"#Constant = 10\n"
     b"Procedure Add(x, y)\n"
     b"  ProcedureReturn x + y\n"
     b"EndProcedure\n"
     b"Structure vec\n"
     b"  x.f\n"
     b"EndStructure\n"
     b"Enumeration\n"
     b"  #One\n"
     b"  #Two\n"
     b"EndEnumeration\n"
     b"Define a = $1F + %1010 + &hFF\n"
     b"s.s = \"str\"\n"
     b"unterminated = \"oops\n"),

    ("freebasic", "basic",
     [FREE_KW, FREE_PP, "-", "-"], "-",
     b"' FreeBasic demo\n"
     b"'$Include \"header.bi\"\n"
     b"#define MAX 10\n"
     b"Dim a As Integer = &h2A\n"
     b"Dim b As Integer = &b1010\n"
     b"Dim c As Integer = %1101\n"
     b"Dim d As Integer = $FF\n"
     b"Print \"hello\"; a\n"
     b"Function f(x As Integer) As Integer\n"
     b"  Return x + 1\n"
     b"End Function\n"
     b"Sub s()\n"
     b"End Sub\n"
     b"Enum color\n"
     b"  red\n"
     b"End Enum\n"
     b"Type vec\n"
     b"  x As Integer\n"
     b"End Type\n"
     b"/'\n"
     b"a block\n"
     b"comment\n"
     b"more\n"
     b"'/\n"
     b"/'* doc block\n"
     b"  @param x an int\n"
     b"  \\return the answer\n"
     b"'/\n"
     b"'* doc line\n"
     b"  \\param y another\n"
     b"'  @param x an int\n"
     b"Dim bad$ = \"unterminated\n"),

    ("freebasic", "folding",
     [FREE_KW, "-", "-", "-"], "fold=1;fold.basic.syntax.based=1",
     b"Function f()\n"
     b"  If 1 Then\n"
     b"    x = 1\n"
     b"  End If\n"
     b"End Function\n"
     b"\n"
     b"Sub s()\n"
     b"End   Sub\n"
     b"Type t\n"
     b"End Type\n"
     b"'{ explicit\n"
     b"y = 2\n"
     b"'}\n"),

    ("conf", "basic",
     [CONF_DIRECTIVES, CONF_PARAMS], "-",
     b"# Apache configuration\n"
     b"ServerRoot \"/etc/apache2\"\n"
     b"Listen 80\n"
     b"ServerName example.com\n"
     b"\n"
     b"<VirtualHost *:80>\n"
     b"  DocumentRoot /var/www/html\n"
     b"  ServerAdmin webmaster@example.com\n"
     b"  ErrorLog \"/var/log/error.log\"\n"
     b"</VirtualHost>\n"
     b"\n"
     b"# a comment line\n"
     b"<FilesMatch \".+\\.php$\">\n"
     b"  SetHandler application/x-httpd-php\n"
     b"</FilesMatch>\n"
     b".htaccess section\n"
     b"127.0.0.1 localhost\n"
     b"192.168.1.10 internal\n"
     b"MaxKeepAliveRequests 100\n"
     b"Timeout 300\n"
     b"value = \"unterminated\n"),

    ("null", "basic",
     ["-", "-", "-", "-"], "-",
     b"just some plain text\n"
     b"with no styling at all\n"
     b"123 and symbols !@#\n"),

    ("indent", "folding",
     ["-", "-", "-", "-"], "fold=1",
     b"line one\n"
     b"  line two indented\n"
     b"    deeper\n"
     b"  back to two\n"
     b"line one again\n"
     b"\n"
     b"    deep after blank\n"),

    ("caml", "basic",
     [CAML_KW, CAML_KW2, CAML_KW3], "-",
     b"(* OCaml demo *)\n"
     b"let rec fact n =\n"
     b"  (* nested (* comment *) here *)\n"
     b"  if n = 0 then 1 else n * fact (n - 1)\n"
     b"\n"
     b"let f = fun x -> x +. 0.5e-3\n"
     b"let h = 0xFF and o = 0o777 and b = 0b1010\n"
     b"let u = 123_456l\n"
     b"\n"
     b"type color = Red | Green | Blue\n"
     b"\n"
     b"let s = \"a \\\"q\\\" str\"\n"
     b"let c = 'a'\n"
     b"let e = '\\n'\n"
     b"let v = 'x\n"
     b"\n"
     b"#load \"unix.cma\";;\n"
     b"# 42 \"demo.ml\"\n"
     b"\n"
     b"let (>>) x y = x\n"
     b"let empty = ()\n"
     b"let arr = [||]\n"
     b"let _ = ignore (Some 1)\n"
     b"let opt = option None\n"
     b"`variant_tag\n"
     b"let d = 0x_1\n"),

    ("caml", "magic_comment",
     [CAML_KW, "-", "-"], "lexer.caml.magic=1",
     b"(* normal comment *)\n"
     b"(* @rc\n"
     b"   read-only magic comment\n"
     b"*)\n"
     b"let x = 1\n"
     b"(*@rc*)\n"),

    ("csound", "basic",
     [CSOUND_OPCODE, CSOUND_HEADER, "-"], "-",
     b"; Csound orchestra example\n"
     b"sr = 44100\n"
     b"kr = 4410\n"
     b"ksmps = 10\n"
     b"nchnls = 2\n"
     b"\n"
     b"instr 1\n"
     b"  a1 oscili p4, p5, 1\n"
     b"  k1 = p6 * 0.5\n"
     b"  i1 = int(k1)\n"
     b"  gk1 init 0\n"
     b"  out a1, a1\n"
     b"endin\n"
     b"\n"
     b"instr 2\n"
     b"  a2 = a1 + exp(k1) : 2\n"
     b"  outs a2, a2\n"
     b"endin\n"
     b"  ; trailing comment with symbols + * / - ~\n"),

    ("csound", "folding",
     [CSOUND_OPCODE, CSOUND_HEADER, "-"], "fold=1",
     b"instr 1\n"
     b"  a1 oscili p4, p5\n"
     b"endin\n"
     b"\n"
     b"instr 2\n"
     b"  if p4 > 0 then\n"
     b"    a2 = a1 * 2\n"
     b"  endif\n"
     b"endin\n"),

    ("avs", "basic",
     [AVS_KW, AVS_FILTERS, AVS_PLUGINS, AVS_FUNCS, AVS_CLIPPROPS, AVS_USER], "-",
     b"# AviSynth script\n"
     b"Version()\n"
     b"\n"
     b"/* a block comment\n"
     b"   /* nested */ still inside\n"
     b"*/\n"
     b"[* alternative block\n"
     b"   [* nested *] tail\n"
     b"*]\n"
     b"\n"
     b"src = AviSource(\"clip.avi\")\n"
     b"global g = true\n"
     b"clip = src.addborders(10, 10, 10, 10)\n"
     b"amplify(2.5)\n"
     b"audiochannels(clip)\n"
     b"myfilter(clip, 1)\n"
     b"s = \"\"\"a triple\nquoted string\"\"\"\n"
     b"n = 3.14159\n"
     b"neg = -7\n"
     b"x = 1,5\n"
     b"z = ,5\n"
     b"return clip\n"),

    ("avs", "folding",
     [AVS_KW, "-", "-", "-", "-", "-"], "fold=1;fold.comment=1",
     b"a = 1\n"
     b"/* block\n"
     b"comment */\n"
     b"if a then\n"
     b"{\n"
     b"  b = 2\n"
     b"}\n"
     b"end\n"),

    ("eiffel", "basic",
     [EIFFEL_KW1], "-",
     b"class APPLICATION\n"
     b"inherit\n"
     b"  ARGUMENTS\n"
     b"create\n"
     b"  make\n"
     b"feature\n"
     b"  make\n"
     b"    local\n"
     b"      n: INTEGER\n"
     b"    do\n"
     b"      -- create the object\n"
     b"      n := 42\n"
     b"      if n > 0 then\n"
     b"        print (n.out + \"%N ok\")\n"
     b"      elseif n < 0 then\n"
     b"        print ('-')\n"
     b"      else\n"
     b"        print ('0')\n"
     b"      end\n"
     b"    rescue\n"
     b"      retry\n"
     b"    end\n"
     b"feature {NONE}\n"
     b"  helper (a: STRING): STRING\n"
     b"    deferred\n"
     b"    end\n"
     b"end -- class APPLICATION\n"
     b"\n"
     b"note\n"
     b"  copyright: \"(c) 2026\"\n"
     b"x'\n"),

    ("eiffelkw", "folding",
     [EIFFEL_KW1], "fold=1",
     b"class A\n"
     b"feature\n"
     b"  foo is\n"
     b"    do\n"
     b"      if x then\n"
     b"        from\n"
     b"        until y\n"
     b"        loop\n"
     b"        end\n"
     b"      end\n"
     b"    end\n"
     b"  bar is\n"
     b"    deferred\n"
     b"    end\n"
     b"end\n"
     b"class B\n"
     b"  check c: True end\n"
     b"end\n"),

    ("spice", "basic",
     [SPICE_KW, SPICE_KW2, SPICE_KW3], "-",
     b"* a leading comment line\n"
     b".title test circuit\n"
     b"*~ alternative comment\n"
     b"V1 in 0 DC 5\n"
     b"R1 in out 1k\n"
     b"C1 out 0 10u\n"
     b".model NMOS nmos level=2\n"
     b".include 'other.cir'\n"
     b"x = 1.5e-3 + 2.7E+2\n"
     b"y = 3..5\n"
     b"tran 1n 100n\n"
     b"print v(out)\n"
     b"foo@bar param:$value\n"),

    ("mmixal", "basic",
     [MMIX_OPS, MMIX_REGS, MMIX_SYMS], "-",
     b" @include file.mms\n"
     b" LOC  #100\n"
     b"label ADDU  $1,$2,$3\n"
     b"      2ADDU $4,$5,rG\n"
     b"      SET    $5,Text_Segment\n"
     b"unknown_op $6,$7\n"
     b"      JMP    @F\n"
     b"      SL     $8,#FF\n"
     b"      STR    \"text\",'A'\n"
     b"      st     $9\n"
     b"commented line with ; symbols\n"
     b"      %char\n"),

    ("kix", "basic",
     [KIX_KW, KIX_FUNCS, KIX_MACROS], "-",
     b"; kixtart script\n"
     b"/* block\n"
     b"   comment */\n"
     b"break on\n"
     b"$var = 1 + 2 * 3\n"
     b"dim $arr[10]\n"
     b"if @error = 0 and $var > 0\n"
     b"  ? \"value: \" + $var\n"
     b"  ? 'single quoted'\n"
     b"  $n = &h2F\n"
     b"  $f = .5\n"
     b"  sleep 1\n"
     b"endif\n"
     b"exit @ERROR\n"
     b"unterminated \"string\n"),

    ("nncrontab", "basic",
     [NCRON_SECT, NCRON_KW, NCRON_MOD], "-",
     b"#( test_task\n"
     b"Every 10 MINUTES\n"
     b"Action:\n"
     b"  START-APP: notepad.exe\n"
     b")#\n"
     b"\ some extended comment\n"
     b"# a plain comment\n"
     b"* * * * *\n"
     b"0 12 * * 1-5\n"
     b"<% HOME %>\n"
     b"MSG: \"hello %USERNAME% and <%PATH%> again\"\n"
     b"VARIABLE-123\n"
     b"\"quoted\"\n"),

    ("lout", "basic",
     [LOUT_KW1, LOUT_KW2, LOUT_KW3], "-",
     b"# a comment\n"
     b"@SysInclude { doc }\n"
     b"@Doc @Text @Begin\n"
     b"@PP\n"
     b"This is a @B{bold} word.\n"
     b"@FilterFrom @InitialFont\n"
     b"def lang @Use\n"
     b"plainidentifier\n"
     b"@unknown_id\n"
     b"num = 3.14 and 42\n"
     b"s = \"a \\\"q\\\" str\"\n"
     b"t = \"oops\n"
     b"x && y || z\n"
     b"@End @Text\n"),

    ("lout", "folding",
     [LOUT_KW1, "-", "-"], "fold=1",
     b"@Doc @Text @Begin\n"
     b"para one\n"
     b"{ nested braces }\n"
     b"@End @Text\n"),

    ("maxima", "basic",
     ["-", "-", "-", "-"], "-",
     b"/* a block comment */\n"
     b"/* multi-line\n"
     b"   comment */\n"
     b"if a then b else c;\n"
     b"for i:1 thru 10 do print(i)$\n"
     b"while x > 0 do x: x - 1;\n"
     b"integrate(x^2, x);\n"
     b"factor(2^10 + 1);\n"
     b"x: 1.5e+3 + 2b-101;\n"
     b"y: 0.12345;\n"
     b"s: \"a string with \\\"quote\\\" \";\n"
     b"t: \"unterminated\n"
     b"z: 42g-5;\n"
     b"a\\*b\n"),

    ("po", "basic",
     ["-", "-", "-", "-"], "-",
     b"# translator comment\n"
     b"#. programmer comment\n"
     b"#: src/main.c:42\n"
     b"#, fuzzy\n"
     b"msgid \"\"\n"
     b"msgstr \"\"\n"
     b"\n"
     b"msgctxt \"context\"\n"
     b"msgid \"Hello, world!\"\n"
     b"msgstr \"Bonjour le monde !\"\n"
     b"\n"
     b"msgid \"one file\"\n"
     b"msgid_plural \"%d files\"\n"
     b"msgstr[0] \"un fichier\"\n"
     b"msgstr[1] \"%d fichiers\"\n"
     b"\n"
     b"msgid \"broken\n"
     b"orphan \"text\"\n"),

    ("po", "folding",
     ["-", "-", "-", "-"], "fold=1;fold.comment=1",
     b"# translator comment\n"
     b"# more comments\n"
     b"\n"
     b"msgid \"a\"\n"
     b"msgstr \"b\"\n"
     b"\n"
     b"msgid \"c\"\n"
     b"msgstr \"d\"\n"),

    ("pov", "basic",
     [POV_KW1, POV_KW2, POV_KW3, POV_KW4, POV_KW5, "-", "-", "-"], "-",
     b"// POV-Ray scene\n"
     b"#version 3.7;\n"
     b"#declare Count = 0;\n"
     b"# declare Spaced = 1;\n"
     b"#bad_directive\n"
     b"\n"
     b"/* a block comment\n"
     b"   /* nested */ still inside\n"
     b"*/\n"
     b"\n"
     b"camera {\n"
     b"  location <0, 1, -5>\n"
     b"  look_at <0, 0, 0>\n"
     b"}\n"
     b"\n"
     b"light_source {\n"
     b"  <10, 10, -10>\n"
     b"  color rgb <1, 1, 1>\n"
     b"}\n"
     b"\n"
     b"sphere {\n"
     b"  <0, 0, 0>, 1\n"
     b"  texture { pigment { color Red } }\n"
     b"}\n"
     b"\n"
     b"#declare S = \"a \\\"q\\\" str\";\n"
     b"#declare U = \"oops\n"
     b"#declare L = \"0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789\n"
     b"\n"
     b"object { sphere }\n"
     b"finish { phong 1.0 }\n"
     b"translate 2.5e-3\n"),

    ("pov", "folding",
     [POV_KW1, "-", "-", "-", "-", "-", "-", "-"], "fold=1;fold.comment=1;fold.directive=1",
     b"union {\n"
     b"  sphere { <0,0,0>, 1 }\n"
     b"  //{ explicit fold\n"
     b"  box { <-1,-1,-1>, <1,1,1> }\n"
     b"  //}\n"
     b"}\n"
     b"/* block\n"
     b"   comment */\n"
     b"#macro M()\n"
     b"  cylinder { <0,0,0>, <0,1,0>, 0.5 }\n"
     b"#end\n"),

    ("sas", "basic",
     [SAS_KW1, SAS_KW2, SAS_KW3, SAS_KW4], "-",
     b"/* block comment */\n"
     b"// line comment\n"
     b"* asterisk comment ending with semicolon;\n"
     b"data work.mydata;\n"
     b"  set other;\n"
     b"  x = 1.5e3 + 0xff;\n"
     b"  length name $ 20;\n"
     b"  label x = \"a label\";\n"
     b"  if x > 2 then y = abs(x);\n"
     b"  else y = -1;\n"
     b"run;\n"
     b"%macro mymac(a, b);\n"
     b"  %if &a > 0 %then %do;\n"
     b"    %let z = %eval(&a + 1);\n"
     b"  %end;\n"
     b"%mend mymac;\n"
     b"%mymac(2, 3);\n"
     b"data _null_;\n"
     b"  z = \"unterminated\n"),

    # Word-buffer boundary: the reference collects macro names and
    # identifiers into 1,000-byte buffers (s[1000]).
    ("sas", "word_buffer_boundary",
     [SAS_KW1, SAS_KW2, SAS_KW3, SAS_KW4], "-",
     b"%" + b"m" * 1_050 + b";\n"
     b"data " + b"x" * 1_050 + b";\n"
     b"run;\n"),

    ("sas", "folding",
     [SAS_KW1, "-", "-", "-"], "fold=1",
     b"data a;\n"
     b"  do i = 1 to 2;\n"
     b"    y = i;\n"
     b"  end;\n"
     b"run;\n"),

    ("asm", "basic",
     [ASM_CPU, ASM_FPU, ASM_REG, ASM_DIR, ASM_DIROPERAND, ASM_EXT, "-", "-"], "-",
     b"section .text\n"
     b"global _start\n"
     b"\n"
     b"_start:\n"
     b"    mov eax, 42\n"
     b"    add ebx, ecx\n"
     b"    fadd st0\n"
     b"    movq mm0, [esi+4]\n"
     b"    ; line comment\n"
     b"    mov eax, 0ffh ; trailing comment\n"
     b"    db 'c', 10, 13\n"
     b"    dw 100b, 777o, 0DEADh\n"
     b"    dd 1.5e10\n"
     b"    .386\n"
     b"    .data\n"
     b"msg db \"a \\\"quoted\\\" string\", 0\n"
     b"    times 4 db 'x'\n"
     b"    xor eax, eax\n"
     b"    cmp eax, ?\n"
     b"    @label: jmp @b\n"
     b"    paddd mm0, mm1\n"
     b"    addpd xmm0, xmm1\n"
     b"    mov eax, dword ptr [bx]\n"
     b"    push near\n"
     b"    call far16 pascal\n"
     b"    lea rdi, [rel msg]\n"
     b"    ret\n"
     b"    unterminated: db \"oops\n"
     b"    mchar db 'z\n"
     b"    bq db `backquoted`\n"),

    ("asm", "comment_directive",
     [ASM_CPU, ASM_FPU, ASM_REG, ASM_DIR, ASM_DIROPERAND, ASM_EXT, "-", "-"], "-",
     b"  comment ~\n"
     b"  this is a comment directive block\n"
     b"  spanning multiple lines\n"
     b"  ~\n"
     b"  mov eax, 1\n"
     b"  comment ~~ ends on same line as delimiter pair\n"
     b"  mov ebx, 2\n"),

    ("asm", "comment_delimiter_override",
     [ASM_CPU, ASM_FPU, ASM_REG, ASM_DIR, ASM_DIROPERAND, ASM_EXT, "-", "-"],
     "lexer.asm.comment.delimiter=|",
     b"  comment |\n"
     b"  with a custom delimiter |\n"
     b"  |\n"
     b"  mov ebx, 2\n"
     b"  comment ~ not a directive now\n"
     b"  ~\n"),

    ("asm", "folding",
     [ASM_CPU, ASM_FPU, ASM_REG, ASM_DIR, ASM_DIROPERAND, ASM_EXT, ASM_FOLDSTART, ASM_FOLDEND],
     "fold=1;fold.asm.syntax.based=1",
     b"begin\n"
     b"  mov eax, 1\n"
     b"end\n"
     b"\n"
     b"proc near\n"
     b"  .if eax\n"
     b"    mov ebx, 2\n"
     b"  .endif\n"
     b"endp\n"
     b"\n"
     b"  ;{ explicit fold\n"
     b"  mov ecx, 3\n"
     b"  ;}\n"),

    ("as", "gnu_syntax",
     [ASM_CPU, ASM_FPU, ASM_REG, ASM_DIR, ASM_DIROPERAND, ASM_EXT, "-", "-"], "-",
     b"# GNU as syntax\n"
     b"    .text\n"
     b"    .globl main\n"
     b"main:\n"
     b"    pushl %ebp\n"
     b"    movl %esp, %ebp\n"
     b"    movl $42, %eax\n"
     b"    addl $1, %eax\n"
     b"    # hash comment for the as lexer\n"
     b"    movl $.L.str, %edi\n"
     b"    .string \"hello\n\"\n"
     b"    popl %ebp\n"
     b"    ret\n"
     b"    movl $0x1F, %edx\n"
     b"    movb $'a', %bl\n"
     b"    # trailing comment\n"
     b"    jmp *%eax\n"),

    ("d", "basic",
     [D_KW1, "-", D_DOC, D_TYPES, D_KW5, D_KW6, D_KW7], "-",
     b"module demo;\n"
     b"\n"
     b"import std.stdio;\n"
     b"\n"
     b"/** Docs for fn.\n"
     b" * Params: x = an int\n"
     b" * Returns: the answer\n"
     b" */\n"
     b"int fn(int x) {\n"
     b"    // line comment\n"
     b"    /* block comment */\n"
     b"    /+ nested /+ comment +/ still +/\n"
     b"    string s = \"a \\\"q\\\" str\";\n"
     b"    char c = '\\n';\n"
     b"    auto raw = r\"C:\\\\path\";\n"
     b"    auto bt = `back tick`;\n"
     b"    writeln(s);\n"
     b"    auto r1 = sqrt(2.0);\n"
     b"    File fh;\n"
     b"    Object o;\n"
     b"    double d = 1.5e+10;\n"
     b"    auto h = 0x1Fp+2;\n"
     b"    auto bin_ = 0b0101 + 123_456;\n"
     b"    auto rng = 0 .. 2;\n"
     b"    foreach (i; 0 .. 3) {\n"
     b"        writeln(i);\n"
     b"    }\n"
     b"    if (x) {\n"
     b"        return 1;\n"
     b"    } else {\n"
     b"        return 0;\n"
     b"    }\n"
     b"}\n"
     b"unittest {\n"
     b"    assert(fn(1) == 1);\n"
     b"}\n"),

    # Word-buffer boundary: the reference collects identifiers into a
    # 1,000-byte buffer (s[1000]) for keyword classification, and
    # doc-comment words into a 100-byte one; these tokens exceed them,
    # pinning the truncation behaviour (prefix lookups cannot match the
    # short keyword tables, so the styling is uniform).
    ("d", "word_buffer_boundary",
     [D_KW1, "-", D_DOC, D_TYPES, D_KW5, D_KW6, D_KW7], "-",
     b"module " + b"m" * 1_050 + b";\n"
     b"int " + b"x" * 120 + b" = 1;\n"
     b"real short = 2;\n"),

    ("d", "comments_and_docs",
     [D_KW1, "-", D_DOC, "-", "-", "-", "-"], "-",
     b"/// doc line with keyword\n"
     b"/// @param x the input\n"
     b"//! bang doc\n"
     b"//// four slashes not doc\n"
     b"/** block doc\n"
     b" * @returns value\n"
     b" */\n"
     b"/*! qt style doc\n"
     b" * @see other\n"
     b" */\n"
     b"/+ outer /+ inner +/ tail +/\n"
     b"/+ unbalanced outer\n"
     b"still in comment\n"
     b"+/\n"
     b"/// @unknownkw bad doc keyword\n"
     b"int x;\n"),

    ("d", "strings",
     [D_KW1, "-", "-", "-", "-", "-", "-"], "-",
     b"auto a = \"plain\";\n"
     b"auto b = \"esc \\\\ q \\\" w\"c;\n"
     b"auto c = 'c';\n"
     b"auto d = 'ab';\n"
     b"auto e = r\"raw \\\\ not escape\";\n"
     b"auto f = q{delimited};\n"
     b"auto g = `backtick`;\n"
     b"auto h = `bt`d;\n"
     b"auto i = \"w\"w;\n"
     b"auto m = x\"hi\";\n"
     b"auto k = 'open\n"
     b"auto j = \"unterminated\n"),

    ("d", "folding",
     [D_KW1, "-", "-", "-", "-", "-", "-"], "fold=1;fold.comment=1",
     b"void main() {\n"
     b"    if (true) {\n"
     b"        //{ explicit\n"
     b"        int i;\n"
     b"        //}\n"
     b"    } else {\n"
     b"        int j;\n"
     b"    }\n"
     b"    /+ nested\n"
     b"       /+ inner +/\n"
     b"     +/\n"
     b"    foreach (x; [1, 2]) {\n"
     b"    }\n"
     b"}\n"),

    ("d", "fold_at_else",
     [D_KW1, "-", "-", "-", "-", "-", "-"], "fold=1;lexer.d.fold.at.else=1",
     b"int f(int x) {\n"
     b"    if (x > 0) {\n"
     b"        return 1;\n"
     b"    } else {\n"
     b"        return 2;\n"
     b"    }\n"
     b"}\n"),

    ("fortran", "basic",
     [FORTRAN_KW1, FORTRAN_KW2, FORTRAN_KW3], "-",
     b"program demo\n"
     b"  implicit none\n"
     b"  integer :: i, n = 10\n"
     b"  real(kind=8) :: pi = 3.14159d0\n"
     b"  doubleprecision :: big = 1.0E+3\n"
     b"  complex :: z = (1.0, 2.0)\n"
     b"  character(len=16) :: s\n"
     b"  n = z'1AF8'\n"
     b"  i = b'0101'\n"
     b"  i = o'777'\n"
     b"  if (i .eq. 5 .and. n .gt. 1) then\n"
     b"     write(*,*) 'it''s here'\n"
     b"  else if (i .ne. 0) then\n"
     b"     s = \"double quoted\" str\n"
     b"  end if\n"
     b"  print *, 'unterminated\n"
     b"  print *, \"also unterminated\n"
     b"  ! a full line comment\n"
     b"  x = 1 ! trailing comment\n"
     b"  !dec$ some directive\n"
     b"  a = b .le. c .or. d\n"
     b"  call sub(a, b)\n"
     b"contains\n"
     b"  subroutine sub(a, b)\n"
     b"    integer, intent(in) :: a\n"
     b"    abs(-1)\n"
     b"  end subroutine sub\n"
     b"end program demo\n"),

    ("fortran", "folding",
     [FORTRAN_KW1, FORTRAN_KW2, "-"], "fold=1",
     b"module mod_a\n"
     b"  integer :: g\n"
     b"contains\n"
     b"  function fn(x) result(y)\n"
     b"    integer :: x, y\n"
     b"    y = x + 1\n"
     b"  end function fn\n"
     b"end module mod_a\n"
     b"\n"
     b"subroutine s1\n"
     b"  integer :: i\n"
     b"  do i = 1, 3\n"
     b"    if (i .gt. 1) then\n"
     b"      cycle\n"
     b"    end if\n"
     b"  end do\n"
     b"end subroutine s1\n"
     b"\n"
     b"program p\n"
     b"  select case (1)\n"
     b"  case (2)\n"
     b"  case default\n"
     b"  end select\n"
     b"  forall (i = 1:1)\n"
     b"  end forall\n"
     b"  where (.true.)\n"
     b"  end where\n"
     b"  associate (a => 1)\n"
     b"  end associate\n"
     b"end program p\n"
     b"  ! comment block a\n"
     b"  ! comment block a\n"
     b"  ! comment block a\n"
     b"  ! comment block a\n"),

    ("fortran", "continuations",
     [FORTRAN_KW1, "-", "-"], "-",
     b"  total = a + &\n"
     b"       b + &\n"
     b"       c\n"
     b"  call foo &\n"
     b"      ! note after continuation\n"
     b"      (arg)\n"
     b"  x = 1 &\n"
     b"     & + 2\n"
     b"#include 'header.inc'\n"
     b"100 continue\n"
     b"  write(*,*) 42_label\n"),

    ("f77", "fixed_format",
     [FORTRAN_KW1, FORTRAN_KW2, "-"], "-",
     b"      PROGRAM MAIN\n"
     b"      INTEGER I\n"
     b"C This is a fixed-format comment line\n"
     b"* Another comment line\n"
     b"      PARAMETER (N=5)\n"
     b" 1234 CONTINUE\n"
     b"      I = 1\n"
     b"      I = I + 1\n"
     b"      WRITE(*,*) 'value: ', I\n"
     b"     +  , 'continued'\n"
     b"      END\n"
     b"      extra text past column 72 is ignored\n"),

    ("f77", "folding",
     [FORTRAN_KW1, "-", "-"], "fold=1",
     b"      PROGRAM MAIN\n"
     b"      DO 10 I=1,3\n"
     b"        IF (I.GT.1) THEN\n"
     b"          GOTO 20\n"
     b"        ENDIF\n"
     b" 10    CONTINUE\n"
     b" 20    WRITE(*,*) I\n"
     b"      END\n"),


    # ------------------------------------------------------------------
    # PL/M (plm)
    # ------------------------------------------------------------------
    ("PL/M", "basic",
     ["procedure end do declare call return if then else while based label"], "-",
     b"DECLARE X LABEL;\n"
     b"$DECLARE CONTROL\n"
     b"/* block\n"
     b"   comment */\n"
     b"CALL SUB;\n"
     b"X = 10;\n"
     b"IF X <= 10 THEN DO;\n"
     b"  Y = X => Z;\n"
     b"END;\n"
     b"WHILE X > 0 DO\n"
     b"  X = X - 1;\n"
     b"END;\n"
     b"1234;\n"
     b"DECLARE LITERALLY 'AB''C';\n"
     b"xyzzy = 12$FF;\n"),

    ("PL/M", "folding",
     ["procedure end do declare call return if then else while"], "fold=1;fold.comment=1",
     b"MAIN: PROCEDURE;\n"
     b"  DO I = 1 TO 10;\n"
     b"    X = X + 1;\n"
     b"  END;\n"
     b"  IF X THEN\n"
     b"    Y = 1;\n"
     b"END MAIN;\n"
     b"/* comment\n"
     b"   block */\n"
     b"NEXT: PROCEDURE;\n"
     b"END NEXT;\n"),

    # ------------------------------------------------------------------
    # Stata (stata)
    # ------------------------------------------------------------------
    ("stata", "basic",
     ["if else foreach forvalues while break continue return exit local global quietly",
      "int float str byte long double"], "-",
     b"use dataset, clear\n"
     b"* comment line first\n"
     b"summarize var1\n"
     b"* not first so this is not a comment?\n"
     b"regress y x\n"
     b"// line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"local x = 5\n"
     b"global g = 10\n"
     b"quietly {\n"
     b"  gen z = 1.5e3\n"
     b"  gen w = .75\n"
     b"}\n"
     b"display \"a $macro `ref' \\ \" + string(x)\n"
     b"foreach i of varlist _all {\n"
     b"  quietly count if `i' > 0\n"
     b"}\n"),

    ("stata", "folding",
     ["if else foreach while quietly", "int float"], "fold=1;fold.at.else=1",
     b"program myprog\n"
     b"  if x {\n"
     b"    quietly {\n"
     b"      gen a = 1\n"
     b"    }\n"
     b"  }\n"
     b"  else {\n"
     b"    gen b = 2\n"
     b"  }\n"
     b"  while x {\n"
     b"    drop y\n"
     b"  }\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # MSC Nastran DMAP (DMAP)
    # ------------------------------------------------------------------
    ("DMAP", "basic",
     ["app module subtable alter begin end do while if then else endif enddo",
      "solve matrix",
      "myext"], "-",
     b"SUBDMAP NAME\n"
     b"MESSAGE 'IT''S A TEST'\n"
     b"STRING = \"QUOTED \"\" INSIDE\" OK\n"
     b"TYPE PARAM = 1.5E3\n"
     b"X = -2.5\n"
     b"MATPRIN A//AUTO\n"
     b"$ whole line comment\n"
     b"APP SOLVE\n"
     b"ENDSUBDMAP\n"
     b"ALTER 'THIS IS A VERY LONG COMMENT LINE THAT GOES PAST COLUMN 72 AND IS IGNORED ENTIRELY BY THE LEXER OK'\n"),

    ("DMAP", "folding",
     ["app module begin end do while if then else endif enddo", "-", "-"],
     "fold=1",
     b"SUBDMAP NAME\n"
     b"DO WHILE I LT 10\n"
     b"  IF J THEN\n"
     b"    A = B\n"
     b"  ELSE IF K THEN\n"
     b"    C = D\n"
     b"  ENDIF\n"
     b"ENDDO\n"
     b"ENDSUBDMAP\n"),

    # ------------------------------------------------------------------
    # Avenue (ave)
    # ------------------------------------------------------------------
    ("ave", "basic",
     ["if then else end while for return break continue exit new nil true false",
      "msgbox stop warn info",
      "self",
      "av file dialog list",
      "table theme view project",
      "make open close add"], "-",
     b"' comment line\n"
     b"if (x = 5) then\n"
     b"  msgbox.info(\"hi\", \"title\")\n"
     b"end\n"
     b"self.make\n"
     b"#123\n"
     b"num = 3.14\n"
     b"av.getproject\n"
     b"s = \"unterminated\n"
     b"next = 2\n"
     b"[list, of, items]\n"
     b"{ block, tokens }\n"),

    ("ave", "folding",
     ["if then else end while for return", "-", "-", "-", "-", "-"], "fold=1",
     b"for each r in tab\n"
     b"  while x do\n"
     b"    if y then\n"
     b"      z = 1\n"
     b"    elseif w then\n"
     b"      z = 2\n"
     b"    end\n"
     b"  end\n"
     b"end\n"
     b"proc(x) { y }\n"),

    # ------------------------------------------------------------------
    # Bullant (bullant)
    # ------------------------------------------------------------------
    ("bullant", "basic",
     ["method case class debug test if lock transaction trap until while end return uses"], "-",
     b"class Point\n"
     b"  method Distance(other Point) returns Float\n"
     b"    @off\n"
     b"    this is inside an off block\n"
     b"    @on\n"
     b"    return 1.5\n"
     b"  end method\n"
     b"end class\n"
     b"# hash comment\n"
     b"until x > 10 do\n"
     b"  x = x + 1\n"
     b"end\n"
     b"s = \"quoted \\\" string\" + 'c'\n"
     b"unterminated = \"oops\n"
     b"123.45 67\n"),

    ("bullant", "folding",
     ["method case class if lock until while end uses"], "fold=1",
     b"class Foo\n"
     b"  method Bar\n"
     b"    if x then\n"
     b"      lock\n"
     b"        while y\n"
     b"          z = 1\n"
     b"        end\n"
     b"      end\n"
     b"    end\n"
     b"  end\n"
     b"end\n"
     b"method Baz\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # ESCRIPT (escript)
    # ------------------------------------------------------------------
    ("escript", "basic",
     ["program function end for foreach while if else elseif return var const",
      "print uses list",
      "myext myfunc"], "-",
     b"program Test\n"
     b"  var x = 5;\n"
     b"  // line comment\n"
     b"  /* block\n"
     b"     comment */\n"
     b"  if (x) then\n"
     b"    print(\"hi\\n\");\n"
     b"  else\n"
     b"    print(\"bye\");\n"
     b"  endif\n"
     b"  #include <file>\n"
     b"  foreach i in (1, 2)\n"
     b"    x = x + 0.5;\n"
     b"  endforeach\n"
     b"  { brace }\n"
     b"  a = b + c - d / e * f;\n"
     b"endprogram\n"
     b"function uses list()\n"
     b"endfunction\n"),

    ("escript", "folding",
     ["program function end for foreach while if else elseif", "-", "myfunc"],
     "fold=1",
     b"program P\n"
     b"  //{ explicit fold\n"
     b"  if x\n"
     b"    y = 1\n"
     b"  endif\n"
     b"  //}\n"
     b"  function q\n"
     b"    while w\n"
     b"      z = 2\n"
     b"    endwhile\n"
     b"  endfunction\n"
     b"endprogram\n"),

    # ------------------------------------------------------------------
    # ANSYS APDL (apdl)
    # ------------------------------------------------------------------
    ("apdl", "basic",
     ["begin prep post", "k l nsel esolve solve", "/prep7 /solu /post1 /title", "*do *enddo *if *endif *get *set",
      "all", "sin cos abs"],
     "-",
     b"/PREP7\n"
     b"! line comment\n"
     b"!! block comment\n"
     b"still in block comment\n"
     b"K,1,0,0,0\n"
     b"L,1,2\n"
     b"*SET,VAL,1.5E2\n"
     b"X = 3 + -4\n"
     b"TITLE = 'APDL'\n"
     b"MSG = \"QUOTED\" + 'S'\n"
     b"unterminated = \"oops\n"
     b"*GET,ANS,ACTIVE,0,TIME\n"
     b"NSIN = SIN(3.14)\n"
     b"y = 1e-3\n"),

    ("apdl", "folding",
     ["begin prep post", "k l", "/solu /post1", "*do *enddo *if *endif", "all", "-"],
     "fold=1",
     b"/SOLU\n"
     b"*DO,I,1,10\n"
     b"  F,I,FY,100\n"
     b"  *IF,I,EQ,5,THEN\n"
     b"    *GET,X,ACTIVE\n"
     b"  *ENDIF\n"
     b"*ENDDO\n"
     b"/POST1\n"
     b"*DOWHILE,X\n"
     b"*ENDDO\n"
     b"PLNSOL,U,SUM\n"),

    # ------------------------------------------------------------------
    # Asymptote (asy)
    # ------------------------------------------------------------------
    ("asy", "basic",
     ["import void return new struct real pair string draw label picture path if else for while", "add"], "-",
     b"import graph;\n"
     b"/* block\n"
     b"   comment */\n"
     b"// line comment\n"
     b"real x = 1.5;\n"
     b"pair p = (1,2);\n"
     b"string s = \"quoted \\\" text\";\n"
     b"char c = 'a';\n"
     b"picture pic;\n"
     b"draw(pic, p);\n"
     b"label(pic, \"L\", p);\n"
     b"# hash first line\n"
     b"path g = (0,0)..(1,1);\n"
     b"unterminated = \"oops\n"
     b"x = y @ z;\n"),

    ("asy", "folding",
     ["import void return real pair draw label struct", "-"],
     "fold=1;fold.comment=1",
     b"void f()\n"
     b"{\n"
     b"  draw((0,0)--(1,1));\n"
     b"  draw((0,1)--(1,0));\n"
     b"  pair q = (2,2);\n"
     b"  label(\"x\", q);\n"
     b"  /* comment\n"
     b"     block */\n"
     b"  while (x) {\n"
     b"    real y;\n"
     b"  }\n"
     b"}\n"
     b"draw((5,5));\n"
     b"label(\"z\", (6,6));\n"),
    # ------------------------------------------------------------------
    # Intel HEX (ihex)
    # ------------------------------------------------------------------
    ("ihex", "basic", ["-", "-", "-", "-"], "-",
     b":0200000212FEEC\n"
     b":04010000DEADBEEFC3\n"
     b":0401040001020304ED\n"
     b":02000004FFFEFD\n"
     b":0102000042BB\n"
     b":00000001FF\n"
     b":020000051234B5\n"
     b":00000003FD\n"
     b":0401080001020304EDFF\n"
     b"garbage line without colon\n"
     b":02\n"),

    ("ihex", "folding", ["-", "-", "-", "-"], "fold=1",
     b":0200000212FEEC\n"
     b":04010000DEADBEEFC3\n"
     b":0401040001020304ED\n"
     b":02000004FFFEFD\n"
     b":0102000042BB\n"
     b":0102040042BB\n"
     b":00000001FF\n"),

    # ------------------------------------------------------------------
    # Motorola S-Record (srec)
    # ------------------------------------------------------------------
    ("srec", "basic", ["-", "-", "-", "-"], "-",
     b"S00248496C\n"
     b"S1040010DEAD60\n"
     b"S205001234DEAD29\n"
     b"S30600123456DEADD2\n"
     b"S5020003FA\n"
     b"S6020003FA\n"
     b"S704001234565F\n"
     b"S80312345660\n"
     b"S9020010ED\n"
     b"SX020003FF\n"
     b"S1040010DEAD61\n"
     b"S1040010DEAD60EE\n"
     b"S1040010DE\n"),

    # ------------------------------------------------------------------
    # Tektronix extended HEX (tehex)
    # ------------------------------------------------------------------
    ("tehex", "basic", ["-", "-", "-", "-"], "-",
     b"%12638000000100ABCD\n"
     b"%126180000001041234\n"
     b"%0E816000000000\n"
     b"%0E616000000001\n"
     b"%12638000000100ABCDFF\n"
     b"%12628000000100ABCD\n"),

    # ------------------------------------------------------------------
    # Windows Registry (registry)
    # ------------------------------------------------------------------
    ("registry", "basic", ["-", "-", "-", "-"], "-",
     b"Windows Registry Editor Version 5.00\n"
     b"; a comment line\n"
     b"\n"
     b"[HKEY_LOCAL_MACHINE\\SOFTWARE\\Test]\n"
     b"\"StringValue\"=\"hello world\"\n"
     b"\"Name with = sign\"=\"val\"\n"
     b"\"Dword\"=dword:00000064\n"
     b"\"Expanded\"=hex(2):25,00,48,00\n"
     b"\"Default\"=@\n"
     b"\n"
     b"[HKEY_CURRENT_USER\\Software\\{B54F3741-5B07-11cf-A4B0-00AA004A55E8}]\n"
     b"\"GUID\"=\"{D27CDB6E-AE6D-11cf-96B8-444553540000}\"\n"
     b"\n"
     b"[-HKEY_LOCAL_MACHINE\\SOFTWARE\\Gone]\n"
     b"\"Esc\"=\"a\\\"b\\\\c\\\\\"\n"
     b"\"Param\"=\"use %1 and %*\"\n"),

    ("registry", "folding", ["-", "-", "-", "-"], "fold=1;fold.compact=1",
     b"[HKEY_LOCAL_MACHINE\\SOFTWARE\\A]\n"
     b"\"One\"=\"1\"\n"
     b"\n"
     b"[HKEY_LOCAL_MACHINE\\SOFTWARE\\A\\Sub]\n"
     b"\"Two\"=\"2\"\n"
     b"[-HKEY_LOCAL_MACHINE\\SOFTWARE\\B]\n"
     b"\"Three\"=\"3\"\n"
     b"   \n"
     b"[HKEY_LOCAL_MACHINE\\SOFTWARE\\C]\n"),
    # ------------------------------------------------------------------
    # SINEX (sinex)
    # ------------------------------------------------------------------
    ("sinex", "basic", ["-", "-", "-", "-"], "-",
     b"%=SNX 2.02 IGS 03:001:00000\n"
     b"*FILE INFORMATION\n"
     b"+SOLUTION/ESTIMATE\n"
     b" 1 A  7403 03:001:00000 03:002:00000  1 0.012345 0.000001\n"
     b" 2 P   7403 03:001:00000 -0.5e-7 12. 3d4\n"
     b" 3 -1.2E+3 .125 99 -99. 1e\n"
     b"-SOLUTION/ESTIMATE\n"
     b"+SOLUTION/APRIORI\n"
     b"-SOLUTION/APRIORI\n"
     b"%=ENDSNX\n"),

    ("sinex", "folding", ["-", "-", "-", "-"], "fold=1;fold.comment=1",
     b"%=SNX 2.02\n"
     b"*FIRST COMMENT\n"
     b"*SECOND COMMENT LINE\n"
     b"*THIRD COMMENT\n"
     b"+SOLUTION/ESTIMATE\n"
     b" 1 A 7403 1.0 2.0\n"
     b" 2 A 7404 1.0 2.0\n"
     b"-SOLUTION/ESTIMATE\n"
     b"+SITE/ID\n"
     b"-SITE/ID\n"
     b"%=ENDSNX\n"),

    # ------------------------------------------------------------------
    # Specman E (specman)
    # ------------------------------------------------------------------
    ("specman", "basic",
     ["struct unit extend when if then else for while repeat until case var",
      "emit check that expect sys",
      "method compute",
      "myuser myevent"], "-",
     b"<'\n"
     b"struct packet {\n"
     b"    %field : uint;\n"
     b"    keep soft field == 5;\n"
     b"};\n"
     b"\n"
     b"unit monitor {\n"
     b"    event my_event;\n"
     b"    my_method() @clk is {\n"
     b"        $1 = 5;\n"
     b"        $20abc;\n"
     b"        if field > 3 {\n"
     b"            emit my_event;\n"
     b"        } else {\n"
     b"            out(\"string \\\" esc\")\n"
     b"        };\n"
     b"    };\n"
     b"};\n"
     b"extend monitor {\n"
     b"    on my_event {\n"
     b"        var x : int;\n"
     b"        x = $2 + 10;\n"
     b"        signal_name is only;\n"
     b"        HDL_PATH = <'top.clk'>;\n"
     b"    };\n"
     b"};\n"
     b"'>\n"
     b"// line comment\n"
     b"//{ fold comment marker\n"
     b"--!\n"
     b"--!\n"),

    ("specman", "folding",
     ["struct unit extend", "-", "-", "-"], "fold=1;fold.at.else=1;fold.comment=1",
     b"struct a {\n"
     b"    if x {\n"
     b"        y = 1;\n"
     b"    } else {\n"
     b"        y = 2;\n"
     b"    };\n"
     b"    while z {\n"
     b"        //{\n"
     b"        w = 3;\n"
     b"        //}\n"
     b"    };\n"
     b"};\n"),

    # ------------------------------------------------------------------
    # Gui4Cli (gui4cli)
    # ------------------------------------------------------------------
    ("gui4cli", "basic",
     ["G4C_GLOBAL", "G4C_EVENT", "attribute_name", "button window", "command open quit"],
     "-", 
     b"G4C_GLOBAL myglobal\n"
     b"G4C_EVENT 'myevent'\n"
     b"command open 'file.txt' ; command quit\n"
     b"attribute_name = 42\n"
     b"button 'Click me'\n"
     b"window 100 200\n"
     b"unknownword here\n"
     b"// line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"var = 'single' + \"double\" & 5\n"
     b"escaped \\\\n text\n"
     b"cmd1 ; cmd2 ; cmd3\n"),

    ("gui4cli", "folding",
     ["G4C_GLOBAL", "G4C_EVENT", "attribute_name", "button", "command"],
     "fold=1;fold.compact=1",
     b"G4C_GLOBAL first\n"
     b"command x\n"
     b"\n"
     b"G4C_EVENT second\n"
     b"command y\n"
     b"G4C_GLOBAL third\n"
     b"command z\n"),

    # ------------------------------------------------------------------
    # 68k Assembly (a68k)
    # ------------------------------------------------------------------
    ("a68k", "basic",
     ["move add lea jmp rts clr", "d0 d1 d2 a0 a1 a7", "org dc ds equ include end",
      "addq subq pea link", "TODO FIXME BUG", "param return brief"],
     "-",
     b"        org $1000\n"
     b"start:  move.l d0,d1\n"
     b"        add.w  #4,d2\n"
     b"        lea    table(pc),a0\n"
     b"        jmp    \\@local\n"
     b"\\@local:\n"
     b"        rts\n"
     b"local:  dc.w   1,2\n"
     b"        clr.l  d1\n"
     b"; this is a comment with TODO marker\n"
     b";\\param a comment doxygen keyword\n"
     b"        moveq  #10,d0\n"
     b"        dc.b   'text'\n"
     b"        dc.b   \"quoted\"\n"
     b"        shift >> 4\n"
     b"        shl << 2\n"
     b"        ds.w   2\n"
     b"        include 'file.s'\n"
     b"        %1010\n"
     b"        $FF0A\n"
     b"        \\1 macro arg\n"
     b"        andi.b #255,d0\n"),

    ("a68k", "folding",
     ["move jmp rts", "d0 d1", "org dc end", "-", "TODO", "-"],
     "fold=1",
     b"        org $1000\n"
     b"start:  move.l d0,d1\n"
     b"        jmp end\n"
     b"end:    rts\n"),
    # ------------------------------------------------------------------
    # SORCUS installation (sorcins)
    # ------------------------------------------------------------------
    ("sorcins", "basic",
     ["OPEN LOAD SETUP", "PARAM1 PARAM2 LEVEL", "MAX MIN TRUE"], "-",
     b"OPEN FILE1\n"
     b"PARAM1 = 5\n"
     b"PARAM2 = MAX\n"
     b"M12 = 7\n"
     b"; comment line\n"
     b"' other comment\n"
     b"LOAD \"filename\"\n"
     b"LEVEL 10 20\n"
     b"UNMAPPED\n"),

    # ------------------------------------------------------------------
    # FlagShip / Harbour (flagship)
    # ------------------------------------------------------------------
    ("flagship", "basic",
     ["function procedure return local private if else endif do while for next",
      "strtran alltrim len substr upper lower",
      "field var",
      "class method data",
      "param return brief"], "-",
     b"function main()\n"
     b"  local x := 5\n"
     b"  local y := .t.\n"
     b"  local z := .f.\n"
     b"  local w := .and.\n"
     b"  if x .and. y .or. z\n"
     b"    x := strtran(\"hi\")\n"
     b"    ? alltrim(\" text \")\n"
     b"  endif\n"
     b"  x = 1.5e3\n"
     b"  y = 0x10 && comment\n"
     b"  // doc comment\n"
     b"  /* block */\n"
     b"  date = {^2024-01-15}\n"
     b"  brace = {1, 2}\n"
     b"  #include \"file.ch\"\n"
     b"  #include <stdio.ch>\n"
     b"  #define CONST 42\n"
     b"return nil\n"),

    ("flagship", "disabled_code",
     ["function procedure return", "-", "-", "-", "-"], "-",
     b"#pragma begindump\n"
     b"this is disabled C code\n"
     b"still disabled\n"
     b"#pragma enddump\n"
     b"local x := 1\n"),

    ("flagship", "folding",
     ["function procedure if endif", "-", "-", "-", "-"], "fold=1",
     b"function a()\n"
     b"  local x := 1\n"
     b"  if x\n"
     b"    x := 2\n"
     b"  endif\n"
     b"return\n"
     b"\n"
     b"procedure b()\n"
     b"  local y := 2\n"
     b"return\n"),

    # ------------------------------------------------------------------
    # PowerBasic (powerbasic)
    # ------------------------------------------------------------------
    ("powerbasic", "basic",
     ["function sub end if then else dim as long integer string rem asm macro"], "fold=1",
     b"#DIM ALL\n"
     b"FUNCTION PbMain() AS LONG\n"
     b"  DIM x AS INTEGER\n"
     b"  x = &HFF\n"
     b"  y = &B1010\n"
     b"  z = &O777\n"
     b"  w = 1.5\n"
     b"  %CONSTANT = 5\n"
     b"  $STRINGCONST = \"hi\"\n"
     b"  #INCLUDE \"win32api.inc\"\n"
     b"  REM this is a comment\n"
     b"  asm int 21h\n"
     b"  ! mov eax, 5\n"
     b"  s$ = \"text\" + \"more\"\n"
     b"  ' quote comment\n"
     b"  IF x > 5 THEN\n"
     b"    y = 2\n"
     b"  ELSE\n"
     b"    y = 3\n"
     b"  END IF\n"
     b"END FUNCTION\n"),

    ("powerbasic", "folding",
     ["function sub end", "-", "-", "-", "-"], "fold=1",
     b"FUNCTION A()\n"
     b"  x = 1\n"
     b"END FUNCTION\n"
     b"STATIC FUNCTION B()\n"
     b"  y = 2\n"
     b"END FUNCTION\n"
     b"SUB C()\n"
     b"  z = 3\n"
     b"END SUB\n"
     b"STATIC SUB D()\n"
     b"  w = 4\n"
     b"END SUB\n"
     b"CALLBACK FUNCTION E()\n"
     b"  v = 5\n"
     b"END FUNCTION\n"
     b"MACRO F = 1\n"
     b"MACRO G(x) = x + 1\n"
     b"MACRO H multiline\n"
     b"  a = 1\n"
     b"END MACRO\n"),

    # ------------------------------------------------------------------
    # DMIS (DMIS)
    # ------------------------------------------------------------------
    ("DMIS", "basic",
     ["DMISMN IF THEN GOTO", "X Y Z", "DEPRECATED", "OLD", "EXTERNINS", "ENDMES"], "-",
     b"DMISMN/'example'\n"
     b"$$ full line comment\n"
     b"FEDAT/SEQNE, 1.5, -2\n"
     b"'string value'\n"
     b"(LABLEXAMPLE) = DATDEF\n"
     b"IF (X .GT. 5) THEN\n"
     b"  (NOTALABEL) = 1\n"
     b"ENDIF\n"
     b"2POINT = FEATURE\n"
     b"-5.5e2 VARIANCE\n"),

    ("DMIS", "folding",
     ["DMISMN IF THEN", "-", "-", "-", "EXTERNINS FINPOS", "ENDMES FINPOS"],
     "fold=1",
     b"DMISMN/'folding'\n"
     b"EXTERNINS/START\n"
     b"  X = 1\n"
     b"ENDMES\n"
     b"EXTERNINS/MID\n"
     b"  Y = 2\n"
     b"ENDMES\n"
     b"FINAL = 3\n"),
    # ------------------------------------------------------------------
    # Structured Text (fcST)
    # ------------------------------------------------------------------
    ("fcST", "basic",
     ["function end_var if then else end_if while do end_while for to end_for case of end_case var var_input var_output",
      "dint int real bool time string", "sqrt abs", "ton tof ctu", "myfb", "x y pragma"], "-",
     b"FUNCTION_BLOCK Timer\n"
     b"VAR_INPUT\n"
     b"  PT : TIME := T#3S;\n"
     b"END_VAR\n"
     b"VAR\n"
     b"  count : INT := 16#FF;\n"
     b"  when : DINT#3S4MS;\n"
     b"END_VAR\n"
     b"IF PT > T#0S THEN\n"
     b"  count := count + 1;\n"
     b"END_IF;\n"
     b"(* block\n"
     b"   comment *)\n"
     b"// line comment\n"
     b"{pragma enable}\n"
     b"x := 'single$'quoted';\n"
     b"s := \"double$\"string\";\n"
     b"n := 3.14159e2;\n"
     b"h := 16#AB_CD;\n"
     b"c := #12;\n"
     b"END_FUNCTION_BLOCK\n"),

    ("fcST", "folding",
     ["function end_function var end_var if end_if while end_while struct end_struct type end_type",
      "-", "-", "-", "-", "-"],
     "fold=1;fold.comment=1;fold.preprocessor=1",
     b"FUNCTION main\n"
     b"VAR\n"
     b"  x : INT;\n"
     b"END_VAR\n"
     b"(* multi\n"
     b"   line comment *)\n"
     b"IF x THEN\n"
     b"  x := 1;\n"
     b"END_IF;\n"
     b"{pragma one}\n"
     b"WHILE x DO\n"
     b"  x := x - 1;\n"
     b"END_WHILE\n"
     b"END_FUNCTION\n"),

    # ------------------------------------------------------------------
    # TAL (TAL)
    # ------------------------------------------------------------------
    ("TAL", "basic",
     ["begin end block asm if then else while for do", "sys builtinfn", "obsolete"], "-",
     b"?source $system.system.tal\n"
     b"?section main\n"
     b"begin\n"
     b"  integer x;\n"
     b"  $builtinfn(x);\n"
     b"  ?assert 1\n"
     b"  -- line comment\n"
     b"  ! block comment\n"
     b"  !* doc comment\n"
     b"  x := \"string\";\n"
     b"  if x then\n"
     b"    x := 12;\n"
     b"  else\n"
     b"    x := 0.5;\n"
     b"  end;\n"
     b"  asm int 21h;\n"
     b"end;\n"),

    ("TAL", "folding",
     ["begin end block section", "-", "-"], "fold=1;fold.comment=1;fold.preprocessor=1",
     b"?section main\n"
     b"begin\n"
     b"  block\n"
     b"    x := 1;\n"
     b"  end;\n"
     b"end;\n"
     b"?section next\n"
     b"begin\n"
     b"end;\n"),

    # ------------------------------------------------------------------
    # TACL (TACL)
    # ------------------------------------------------------------------
    ("TACL", "basic",
     ["builtinf", "labels", "commands"], "-",
     b"?section setup\n"
     b"[label1] some text\n"
     b"== this is a comment line\n"
     b"{ block comment }\n"
     b"{* doc comment *}\n"
     b"#command1 arg\n"
     b"|builtinvar|\n"
     b"comment this is a comment to eol\n"
     b"variable = \"string value\";\n"
     b"?\n"
     b"another command here\n"
     b"== another comment\n"),

    ("TACL", "folding",
     ["keyword", "labels", "commands"], "fold=1;fold.comment=1;fold.preprocessor=1",
     b"?section main\n"
     b"[one]\n"
     b"cmd1\n"
     b"cmd2\n"
     b"[two]\n"
     b"cmd3\n"
     b"=={\n"
     b"cmd4\n"
     b"==}\n"),

    # ------------------------------------------------------------------
    # CIL (cil)
    # ------------------------------------------------------------------
    ("cil", "basic",
     ["assembly class method static void string int32", "custom extends field", "ldstr ldarg add ret call"], "-",
     b".assembly hello {}\n"
     b".class public Program extends [mscorlib]System.Object\n"
     b"{\n"
     b"  .method static void Main() cil managed\n"
     b"  {\n"
     b"    .entrypoint\n"
     b"    ldstr \"Hello, World\"  // line comment\n"
     b"    call void [mscorlib]System.Console::WriteLine(string)\n"
     b"    /* block\n"
     b"       comment */\n"
     b"    ret\n"
     b"  } // end of method\n"
     b"}\n"
     b"target:\n"
     b"ldarg.0\n"
     b"next: br target\n"),

    ("cil", "folding",
     ["class method", "field", "ret"], "fold=1;fold.comment=1;fold.compact=1",
     b".class A\n"
     b"{\n"
     b"  .method m1\n"
     b"  {\n"
     b"    ret\n"
     b"  }\n"
     b"  .method m2\n"
     b"  {\n"
     b"    ret\n"
     b"  }\n"
     b"}\n"),

    # ------------------------------------------------------------------
    # EDIFACT (edifact)
    # ------------------------------------------------------------------
    ("edifact", "basic", ["-", "-", "-", "-"], "-",
     b"UNA:+.? '\n"
     b"UNH+1+INVOIC:D:96A:EN'\n"
     b"BGM+380+12345+9'\n"
     b"DTM+137:20240101:102'\n"
     b"UNS+S'\n"
     b"UNT+4+1'\n"
     b"bad segment here\n"
     b"UNZ+1+1'\n"),

    ("edifact", "folding", ["-", "-", "-", "-"], "fold=1",
     b"UNA:+.? '\n"
     b"UNH+1+INVOIC:D:96A:EN'\n"
     b"BGM+380+12345+9'\n"
     b"UNS+S'\n"
     b"UNT+4+1'\n"
     b"UNZ+1+1'\n"),

    ("edifact", "un_all", ["-", "-", "-", "-"], "fold=1;lexer.edifact.highlight.un.all=1",
     b"UNA:+.? '\n"
     b"UNB+UNOC:3+SENDER+RECEIVER+240101:1200+REF1'\n"
     b"UNH+1+INVOIC'\n"
     b"UNZ+1+REF1'\n"),

    # ------------------------------------------------------------------
    # X12 (x12)
    # ------------------------------------------------------------------
    ("x12", "envelope", ["-", "-", "-", "-"], "-",
     b"ISA*00*          *00*          *ZZ*SSSSSSSSSSSSSSS*ZZ*RRRRRRRRRRRRRRR*060915*1149*U*00501*000000001*0*P*:~\n"
     b"GS*PO*SENDER*RECEIVER*20240101*1200*1*X*005010~\n"
     b"ST*850*0001~\n"
     b"BEG*00*SA*ORDER123**20240101*VENDOR123~\n"
     b"SE*3*0001~\n"
     b"GE*1*1~\n"
     b"IEA*1*000000001~"
),

    ("x12", "folding", ["-", "-", "-", "-"], "fold=1",
     b"ISA*00*          *00*          *ZZ*SSSSSSSSSSSSSSS*ZZ*RRRRRRRRRRRRRRR*060915*1149*U*00501*000000001*0*P*:~\n"
     b"GS*PO*SENDER*RECEIVER*20240101*1200*1*X*005010~\n"
     b"ST*850*0001~\n"
     b"BEG*00*SA*ORDER123**20240101*VENDOR123~\n"
     b"SE*3*0001~\n"
     b"GE*1*1~\n"
     b"IEA*1*000000001~"
),
    # ------------------------------------------------------------------
    # MPT LOT (lot)
    # ------------------------------------------------------------------
    ("lot", "basic", ["-", "-", "-", "-"], "-",
     b"+ LOT 12345\r\n"
     b"| Device  ABC-123\r\n"
     b": Set limits\r\n"
     b"test1 PASSED 0.5ms\r\n"
     b"test2 PASSED 1.0ms\r\n"
     b"test3 FAILED 3.0ms\r\n"
     b"* measurement abort\r\n"
     b"- Section break\r\n"
     b"    indented pass line\r\n"
     b"final status PASSED\r\n"
     b"ABORTED\r\n"
     b"\r\n"),

    ("lot", "folding", ["-", "-", "-", "-"], "fold=1",
     b"+ header line\r\n"
     b"test1 PASSED\r\n"
     b"test2 PASSED\r\n"
     b"test3 FAILED\r\n"
     b"test4 PASSED\r\n"
     b"- break\r\n"
     b"test5 PASSED\r\n"
     b"lot PASSED\r\n"),

    # ------------------------------------------------------------------
    # REBOL (rebol)
    # ------------------------------------------------------------------
    ("rebol", "basic",
     [REBOL_KW, REBOL_KW2, REBOL_KW3], "-",
     b"REBOL [\n"
     b"    ; a line comment\n"
     b"    Title: \"My Script\"\n"
     b"    print \"hello world\"\n"
     b"    alert \"quoted ^\" string\"\n"
     b"    braced {multi\n"
     b"line} tail\n"
     b"    print/only \"with refinement\"\n"
     b"    sum: add 10 20\n"
     b"    size: 640x480\n"
     b"    version: 1.2.3\n"
     b"    today: 2005-04-07\n"
     b"    clock: 10:30\n"
     b"    price: $12.99\n"
     b"    page: %index.html\n"
     b"    tag: <b>bold</b>\n"
     b"    issue: #issue-1\n"
     b"    bin: #{12345678}\n"
     b"    mail: user@host.com\n"
     b"    site: http://www.rebol.com\n"
     b"    word-at-eol\n"
     b"    123 (paren)\n"
     b"    comment {block comment\n"
     b"still comment}\n"
     b"    after-block\n"
     b"]\n"),

    ("rebol", "wordlists",
     ["print overlap", "alpha", "beta", "gamma", "delta", "epsilon", "zeta",
      "overlap eighth"],
     "-",
     b"one two alpha beta gamma delta epsilon zeta eighth\n"
     b"overlap print\n"
     b"ONE TWO\n"
     b"print/skip tail\n"),

    ("rebol", "folding",
     [REBOL_KW, REBOL_KW2, REBOL_KW3], "fold=1",
     b"REBOL [\n"
     b"  blocks: [\n"
     b"    inner: [1 2 3]\n"
     b"    data: {\n"
     b"nested brace string\n"
     b"}\n"
     b"  ]\n"
     b"  ; comment with [brackets]\n"
     b"  tail: none\n"
     b"]\n"
     b"after\n"),

    # ------------------------------------------------------------------
    # MSSQL (mssql)
    # ------------------------------------------------------------------
    ("mssql", "basic",
     [MSSQL_KW_STATEMENTS, MSSQL_KW_DATA_TYPES, MSSQL_KW_SYSTABLES,
      MSSQL_KW_GLOBAL_VARIABLES, MSSQL_KW_FUNCTIONS, MSSQL_KW_STORED_PROCEDURES,
      MSSQL_KW_OPERATORS],
     "-",
     b"-- line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"CREATE TABLE orders (\n"
     b"    id int PRIMARY KEY,\n"
     b"    name varchar(50) NOT NULL,\n"
     b"    price decimal(10,2),\n"
     b"    created datetime DEFAULT getdate()\n"
     b");\n"
     b"SELECT o.name, \"quoted col\", [bracketed col] FROM sysobjects o\n"
     b"WHERE o.id = @@error AND o.crdate > @start_date;\n"
     b"DECLARE @count int;\n"
     b"SET @count = 42\n"
     b"PRINT 'it''s a string'\n"
     b"EXEC sp_fulltext_database 'enable'\n"
     b"SELECT a FROM t1 INTERSECT SELECT b FROM t2;\n"
     b"UPDATE t SET x = x * 2 WHERE y >= 10 AND z <> 5;\n"
     b"INSERT INTO orders (id) VALUES (100);\n"),

    ("mssql", "nested_comments",
     [MSSQL_KW_STATEMENTS, MSSQL_KW_DATA_TYPES, MSSQL_KW_SYSTABLES,
      MSSQL_KW_GLOBAL_VARIABLES, MSSQL_KW_FUNCTIONS, MSSQL_KW_STORED_PROCEDURES,
      MSSQL_KW_OPERATORS],
     "-",
     b"/**\n"
     b" /*\n"
     b"  nested comment\n"
     b"  /*\n"
     b"    /****** Object: Table [dbo].[Issue] ******/\n"
     b"   */\n"
     b"  */\n"
     b" */\n"
     b"select 1\n"
     b"select /* inline */ 2\n"
     b"-- trailing unterminated /* comment\n"
     b"select 3\n"),

    ("mssql", "folding",
     [MSSQL_KW_STATEMENTS, MSSQL_KW_DATA_TYPES, MSSQL_KW_SYSTABLES,
      MSSQL_KW_GLOBAL_VARIABLES, MSSQL_KW_FUNCTIONS, MSSQL_KW_STORED_PROCEDURES,
      MSSQL_KW_OPERATORS],
     "fold=1;fold.comment=1",
     b"begin\n"
     b"    select 1\n"
     b"    if x\n"
     b"    begin\n"
     b"        select 2\n"
     b"    end\n"
     b"    case\n"
     b"        when 1\n"
     b"    end\n"
     b"end\n"
     b"/* comment\n"
     b"   spanning lines */\n"
     b"select 3\n"
     b"begin\n"
     b"    select 4\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # Scriptol (scriptol)
    # ------------------------------------------------------------------
    ("scriptol", "basic",
     [SCRIPTOL_KW], "-",
     b"// cstyle comment\n"
     b"` line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"class Foo extends Bar\n"
     b"    int x = 10\n"
     b"    real y = 1.5\n"
     b"    print \"x = \" + x\n"
     b"    text msg = 'single quoted'\n"
     b"    object.method.field = nil\n"
     b"    result = 42\n"
     b"    a = (b + c) * 2 - d / e\n"
     b"    if x > 1 and y < 2\n"
     b"        print \"big\"\n"
     b"    end\n"),

    ("scriptol", "strings",
     [SCRIPTOL_KW], "-",
     b"a = \"double\"\n"
     b"b = 'single'\n"
     b"c = \"\"\"triple\n"
     b"still triple\n"
     b"\"\"\"\n"
     b"d = '''triple single\n"
     b"'''\n"
     b"e = 'unterminated\n"
     b"next line default\n"
     b"f = \"with \\\"escaped\\\" quotes\"\n"
     b"g = \"and \\'single\\' escapes\"\n"
     b"h = 1 ` after space is comment\n"
     b"i = 2`` persistent comment\n"
     b"j = ` plain comment\n"),

    ("scriptol", "folding",
     [SCRIPTOL_KW], "fold=1",
     b"class Foo\n"
     b"    int x\n"
     b"    method bar\n"
     b"        if x\n"
     b"            print 1\n"
     b"        end\n"
     b"\n"
     b"    after blank\n"
     b"    ` comment treated as whitespace\n"
     b"    more code\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # AsciiDoc (asciidoc)
    # ------------------------------------------------------------------
    ("asciidoc", "basic", ["-", "-", "-", "-"], "-",
     b"= Title level 1\n"
     b"== Level 2\n"
     b"=== Level 3\n"
     b"==== Level 4\n"
     b"===== Level 5\n"
     b"====== Level 6\n"
     b"\n"
     b"* unordered item\n"
     b"** nested item\n"
     b". ordered item\n"
     b".. nested ordered\n"
     b"> blockquote text\n"
     b"\n"
     b"*strong* and **stronger** not at start\n"
     b"_emphasis_ and __more__\n"
     b"escaped \\* not strong\n"
     b"https://example.com[link text]\n"),

    ("asciidoc", "blocks", ["-", "-", "-", "-"], "-",
     b":author: Jane Doe\n"
     b":toc:\n"
     b"\n"
     b"----\n"
     b"code block\n"
     b"* not a list\n"
     b"----\n"
     b"\n"
     b"++++\n"
     b"passthrough <b>html</b>\n"
     b"++++\n"
     b"\n"
     b"////\n"
     b"comment block\n"
     b"////\n"
     b"\n"
     b"....\n"
     b"literal block\n"
     b"....\n"
     b"\n"
     b"// line comment\n"
     b"+literal span+\n"
     b"[[not a link]] text\n"
     b"kbd:[Ctrl-X]\n"
     b"btn:[OK]\n"
     b"link:file.adoc[link]\n"
     b"mailto:someone@example.com[]\n"
     b"include::file.adoc[]\n"
     b"ifdef::attr[]\n"
     b"stem:[x^2]\n"
     b"NOTE: note text\n"
     b"TIP: tip text\n"
     b"WARNING: warning text\n"
     b"CAUTION: caution\n"
     b"IMPORTANT: important\n"),

    # ------------------------------------------------------------------
    # Terminal escape sequences (escseq)
    # ------------------------------------------------------------------
    ("escseq", "basic", ["-", "-", "-", "-"], "-",
     b"\x1b[0m reset\n"
     b"\x1b[1;31m bold red\n"
     b"text before \x1b[42m green back\n"
     b"\x1b[K erase\n"
     b"\x1b[0u unknown\n"
     b"\x1b[unterminated\n"
     b"plain line without sequences\n"
     b"two \x1b[31m sequences \x1b[44m in line\n"),

    ("escseq", "colour_text", ["-", "-", "-", "-"],
     "lexer.escseq.colour.text=1",
     b"\x1b[0m reset\n"
     b"\x1b[1m bright\n"
     b"\x1b[31m red on default\n"
     b"\x1b[31;44m red on blue\n"
     b"\x1b[1;32m bright green\n"
     b"\x1b[0;1;31;44m composite\n"
     b"\x1b[90;103m bright fore and back\n"
     b"\x1b[22m not bright\n"
     b"\x1b[38;5;196m xterm 256\n"
     b"\x1b[100m back 100\n"
     b"\x1b[K then default\n"
     b"\x1b[1m one \x1b[31m two \x1b[0m three\n"),

    # ------------------------------------------------------------------
    # Magik SF (magiksf)
    # ------------------------------------------------------------------
    ("magiksf", "basic",
     [MAGIK_ACCESSORS, MAGIK_PRAGMATICS, MAGIK_CONTAINERS, MAGIK_FLOW,
      MAGIK_CHARACTERS, MAGIK_FOLD_CONTAINERS],
     "-",
     b"## hyper comment line\n"
     b"# plain comment line\n"
     b"_method demo.example _self\n"
     b"    _pragma private\n"
     b"    x << _global\n"
     b"    write(\"hello %space world\", :symbolic_expr|with|pipe)\n"
     b"    %newline %tab %unknownchar %7\n"
     b"    _if x _is 1 _then 2 _else 3 _endif\n"
     b"    label @label1 @2bad\n"
     b"    (brace) {bracket} [sqbracket]\n"
     b"    > < . , + - / * ~ $ =\n"
     b"    _self %_ %! %? %_x\n"
     b"_endmethod\n"),

    ("magiksf", "quirks",
     [MAGIK_ACCESSORS, MAGIK_PRAGMATICS, MAGIK_CONTAINERS, MAGIK_FLOW,
      MAGIK_CHARACTERS, MAGIK_FOLD_CONTAINERS],
     "-",
     b"_method# comment starts mid keyword\n"
     b"_self\"string\" _then tail\n"
     b":symbol\"str\" after\n"
     b"@label \"str\" tail\n"
     b"_self %\"quoted\"\n"
     b"unterminated \"string\n"
     b"still string at doc end\n"
     b"_loop\n"
     b"body\n"
     b"_endloop\n"),

    ("magiksf", "folding",
     [MAGIK_ACCESSORS, MAGIK_PRAGMATICS, MAGIK_CONTAINERS, MAGIK_FLOW,
      MAGIK_CHARACTERS, MAGIK_FOLD_CONTAINERS],
     "fold=1;fold.compact=1",
     b"_method outer\n"
     b"    _if flag\n"
     b"    _then\n"
     b"        _block\n"
     b"            inner\n"
     b"        _endblock\n"
     b"    _endif\n"
     b"    {\n"
     b"        bracketed\n"
     b"    }\n"
     b"    [array]\n"
     b"_endmethod\n"
     b"_proc p\n"
     b"    _loop\n"
     b"        body\n"
     b"    _endloop\n"
     b"_endproc\n"),

    # ------------------------------------------------------------------
    # Zig (zig)
    # ------------------------------------------------------------------
    ("zig", "basic",
     [ZIG_KW, ZIG_KW_TYPES, ZIG_KW_TERTIARY, ZIG_KW_GLOBAL_TYPES],
     "-",
     b"//! top-level doc comment\n"
     b"const std = @import(\"std\");\n"
     b"/// a doc comment\n"
     b"// a plain comment\n"
     b"const Timestamp = struct {\n"
     b"    seconds: i64,\n"
     b"    pub fn unixEpoch() Timestamp {\n"
     b"        return Timestamp{\n"
     b"            .seconds = 0,\n"
     b"        };\n"
     b"    }\n"
     b"};\n"
     b"fn main() !void {\n"
     b"    const Vec3 = struct { x: f32, y: f32 };\n"
     b"    var buf: [10]u8 = undefined;\n"
     b"    const ok: bool = true and false;\n"
     b"    const decimal_int = 98222;\n"
     b"    const hex_int = 0xff;\n"
     b"    const binary_int = 0b11110000;\n"
     b"    const float_val = 123.0E+77;\n"
     b"    @import(\"std\").debug.print(\"hi\", .{});\n"
     b"    x += 1;\n"
     b"}\n"),

    ("zig", "escapes_multiline",
     [ZIG_KW, ZIG_KW_TYPES, ZIG_KW_TERTIARY, ZIG_KW_GLOBAL_TYPES],
     "-",
     b"const bytes = \"hello\\u{12345678}\";\n"
     b"const short = \"tab\\t and \\x41 hex\";\n"
     b"const c1 = '\\x65';\n"
     b"const c2 = '\\u{1f4a9}';\n"
     b"const c3 = '\\n';\n"
     b"const s = @\"identifier with spaces\";\n"
     b"const bad = \"unterminated\n"
     b"next line\n"
     b"const ch = '\n"
     b"also unterminated\n"
     b"const ml =\n"
     b"    \\\\#include <stdio.h>\n"
     b"    \\\\\n"
     b"    \\\\int main() { return 0; }\n"
     b";\n"
     b"after\n"),

    ("zig", "folding",
     [ZIG_KW, ZIG_KW_TYPES, ZIG_KW_TERTIARY, ZIG_KW_GLOBAL_TYPES],
     "fold=1",
     b"//! top\n"
     b"const A = struct {\n"
     b"    fn f() void {\n"
     b"        if (x) {\n"
     b"            y();\n"
     b"        }\n"
     b"    }\n"
     b"};\n"
     b"// comment run one\n"
     b"// comment run two\n"
     b"// comment run three\n"
     b"const ml =\n"
     b"    \\\\line1\n"
     b"    \\\\line2\n"
     b";\n"
     b"const B = [2]u8{1, 2};\n"),

    # ------------------------------------------------------------------
    # KVIrc script (kvirc)
    # ------------------------------------------------------------------
    ("kvirc", "basic",
     [KVIRC_KW, KVIRC_FUNCTION_KW], "-",
     b"# full-line comment\n"
     b"echo \"hello $nick and %chan\"\n"
     b"if (%count > 0) {\n"
     b"    file.copy src dst\n"
     b"    system::exec ls\n"
     b"    echo eval halt notakeyword\n"
     b"    x = $length(%name) + 42\n"
     b"    y = %array[] + 1.5\n"
     b"    join(#kvirc)\n"
     b"    foreach (%i; $array.size)\n"
     b"        length lowercase substring\n"
     b"}\n"
     b"/* block comment\n"
     b"   still comment */ after\n"
     b"\"unterminated string\n"
     b"next line\n"),

    ("kvirc", "strings",
     [KVIRC_KW, KVIRC_FUNCTION_KW], "-",
     b"echo \"plain $func %var text\"\n"
     b"echo \"escaped \\\" quote and \\$func and \\%var\"\n"
     b"echo \"multi $str.length %chan[x] middle\" tail\n"
     b"x = \"escaped newline at end \\\n"
     b"still string\"\n"
     b"y = \"ends abruptly\n"
     b"next line\n"),

    ("kvirc", "folding",
     [KVIRC_KW, KVIRC_FUNCTION_KW], "fold=1",
     b"if (%x) {\n"
     b"    echo a\n"
     b"    if (%y) {\n"
     b"        echo b\n"
     b"    }\n"
     b"    /* comment with { and } braces */\n"
     b"    echo c\n"
     b"}\n"
     b"while (1) {\n"
     b"    echo d\n"
     b"}\n"),

    # ------------------------------------------------------------------
    # CoffeeScript (coffeescript)
    # ------------------------------------------------------------------
    ("coffeescript", "basic",
     [CS_COFFEE_KW, CS_COFFEE_KW2, "-", CS_COFFEE_GLOBAL], "-",
     b"# a line comment\n"
     b"###\n"
     b"block comment\n"
     b"###\n"
     b"class Foo extends Bar\n"
     b"  constructor: (@name) ->\n"
     b"    console.log \"hello #{name} and #{1 + 2}\"\n"
     b"  add: (x, y) -> x + y\n"
     b"  @instance = 42\n"
     b"  value = if ok then true else false\n"
     b"  nums = [1, 2.5, 0x1f, 1e-3]\n"
     b"  Object.keys window.document\n"
     b"  'single quoted'\n"
     b"  \"double #{'nested'} quoted\"\n"),

    # Word-buffer boundary: the reference collects identifiers into
    # a 1,000-byte buffer (s[1000]).
    ("coffeescript", "word_buffer_boundary",
     [CS_COFFEE_KW, CS_COFFEE_KW2, "-", CS_COFFEE_GLOBAL], "-",
     b"str" + b"i" * 1_050 + b" = 1\n"
     b"fn" + b"f" * 120 + b" = -> 2\n"
     b"x = 3\n"),

    ("coffeescript", "regex_verbose",
     [CS_COFFEE_KW, CS_COFFEE_KW2, "-", CS_COFFEE_GLOBAL], "-",
     b"pattern = /ab+c/gi\n"
     b"after = x+++/ptn/\n"
     b"ok = return /kw regex/\n"
     b"a = b / c / d\n"
     b"verbose = /// comment\n"
     b"  # a comment line\n"
     b"  [a-z]+\n"
     b"/// tail\n"
     b"z = yes and no or on or off\n"
     b"unless undefined then null\n"),

    ("coffeescript", "folding",
     [CS_COFFEE_KW, CS_COFFEE_KW2, "-", CS_COFFEE_GLOBAL],
     "fold=1;fold.coffeescript.comment=1",
     b"class Outer\n"
     b"  constructor: ->\n"
     b"    if x\n"
     b"      a()\n"
     b"    else\n"
     b"      b()\n"
     b"  # comment line one\n"
     b"  # comment line two\n"
     b"  # comment line three\n"
     b"  method: ->\n"
     b"    c()\n"
     b"\n"
     b"plain = 1\n"),

    # ------------------------------------------------------------------
    # Txt2tags (txt2tags)
    # ------------------------------------------------------------------
    ("txt2tags", "basic", ["-", "-", "-", "-"], "-",
     b"= Header 1 =\n"
     b"== Header 2 ==\n"
     b"=== Header 3 ===\n"
     b"==== Header 4 ====\n"
     b"===== Header 5 =====\n"
     b"====== Header 6 ======\n"
     b"+ Numbered title 1 +\n"
     b"++ Numbered title 2 ++\n"
     b"plain text with **bold**, //italic//, __underline__ and --strikeout--\n"
     b"also ``code`` and |table| cells\n"
     b"escaped \\* not bold\n"
     b"% a comment line\n"
     b"%! option line\n"
     b"%!preproc a preproc line\n"
     b"%!postproc a postproc line\n"),

    ("txt2tags", "lists_blocks", ["-", "-", "-", "-"], "-",
     b"- unordered item\n"
     b"- another\n"
     b"1. ordered one\n"
     b"12. ordered twelve\n"
     b"1.x not ordered\n"
     b": definition list\n"
     b"=. special numbered title\n"
     b"+ plus list item\n"
     b"  +  indented alt ordered\n"
     b"\"\"\"blockquote line\n"
     b"more text after the quote\n"
     b"\n"
     b"----------------------------------------\n"
     b"----\n"
     b"\n"
     b"```\n"
     b"code block\n"
     b"* not a list\n"
     b"```\n"
     b"after block\n"),

    ("txt2tags", "links", ["-", "-", "-", "-"], "-",
     b"[link text]\n"
     b"[link with url](http://example.com)\n"
     b"[reference][ref] and ![inline image](x.png)\n"
     b"[first] then (second) parens\n"
     b"[unterminated link\n"
     b"no link here] tail\n"),

    ("tcmd", "basic",
     [TCMD_KW, "-", "-", "-"], "-",
     b"@echo off\n"
     b"rem this is a comment line\n"
     b":: fake label comment\n"
     b":start\n"
     b"echo Need an argument\n"
     b"set file=%1\n"
     b"iff %file then\n"
     b"  grep \"local\" %file\n"
     b"else\n"
     b"  echo No file !file!.\n"
     b"endiff\n"
     b"Q: \n"
     b"C:\\n"
     b"goto :end\n"
     b"echo.\n"
     b"echo:hello\n"
     b"path=c:\\bin\n"
     b"E:\\dir\n"
     b"echo done\n"
     b":end\n"
     b"ENDLOCAL\n"),

    ("tcmd", "variables",
     [TCMD_KW, "-", "-", "-"], "-",
     b"echo %1 %2 %* %#\n"
     b"echo %~dpnxf\n"
     b"echo %~x\n"
     b"echo %%~f\n"
     b"echo %PATH% %temp%\n"
     b"echo %%a %%\n"
     b"echo !delayed! !unclosed\n"
     b"echo !x!+!y!\n"
     b"set /a 1+2\n"
     b"echo %[10]\n"),

    ("tcmd", "longword",
     [TCMD_KW, "-", "-", "-"], "-",
     b"xxxxxxxx" + b"x" * 290 + b" tail\n"
     b"word " + b"y" * 300 + b"\n"),

    # Line-buffer boundary: the reference copies each line into a
    # 16,384-byte stack buffer (lineBuffer[16384], LexTCL.cxx's TCMD
    # path) before scanning; this line exceeds it, pinning the
    # observable behaviour past the clamp.
    ("tcmd", "longline",
     [TCMD_KW, "-", "-", "-"], "-",
     b"echo " + b"L" * 17_000 + b" tail\n"
     b"echo short\n"
     b"rem " + b"M" * 16_500 + b" end\n"),

    ("tcmd", "operators",
     [TCMD_KW, "-", "-", "-"], "-",
     b"echo a | findstr b\n"
     b"echo c && echo d || echo e\n"
     b"(dir & dir) > out.txt 2>&1\n"
     b"if \"a\" == \"b\" echo same\n"
     b"echo (nested parens) more\n"
     b"set x=1\n"
     b"type NUL | find \"x\" > nul\n"),

    ("tcmd", "folding",
     [TCMD_KW, "-", "-", "-"], "fold=1",
     b"do i = 1 to 10\n"
     b"  echo %i\n"
     b"enddo\n"
     b"iff a eq b then\n"
     b"  echo yes\n"
     b"else\n"
     b"  echo no\n"
     b"endiff\n"
     b"switch %1\n"
     b"  case 1\n"
     b"endswitch\n"
     b"text\n"
     b"raw text block\n"
     b"endtext\n"
     b"(echo one\n"
     b" echo two)\n"
     b"plain line\n"),

    # ------------------------------------------------------------------
    # Hollywood (hollywood)
    # ------------------------------------------------------------------
    ("hollywood", "basic",
     [HOLLYWOOD_KW, HOLLYWOOD_API, HOLLYWOOD_PLUGIN_API, HOLLYWOOD_PLUGIN_METHODS], "-",
     b"; line comment\n"
     b"/* block\n"
     b"comment */\n"
     b"Function Main()\n"
     b"  Local x = 10\n"
     b"  x = x + 1.5\n"
     b"  x = x + .25\n"
     b"  y = $FF\n"
     b"  z = 0x1a2b\n"
     b"  If x > 1 Then Print(\"hi\")\n"
     b"EndFunction\n"
     b"Print(\"hello\")\n"
     b"pdf.OpenDocument(1)\n"
     b"cairo.context(x)\n"
     b"brush.AddColorStopRGB(0, 0, 0)\n"
     b"#myConstant\n"
     b"@PREPROCESSOR\n"
     b"a = b\n"
     b"circle 1\n"),

    ("hollywood", "strings_blocks",
     [HOLLYWOOD_KW, HOLLYWOOD_API, HOLLYWOOD_PLUGIN_API, HOLLYWOOD_PLUGIN_METHODS], "-",
     b"a$ = \"hello \\\"world\\\"\"\n"
     b"b$ = \"multi\n"
     b"c$ = \"string with /* not comment */\"\n"
     b"d = [[block\n"
     b"string]]\n"
     b"e = [[nested ]] still]]\n"
     b"f = \"unterminated\n"
     b"g = \"in /* string */ \"\n"
     b"h = 3.1415\n"),

    ("hollywood", "folding",
     [HOLLYWOOD_KW, HOLLYWOOD_API, HOLLYWOOD_PLUGIN_API, HOLLYWOOD_PLUGIN_METHODS],
     "fold=1;fold.compact=1",
     b"Function A()\n"
     b"EndFunction\n"
     b"\n"
     b"Function B()\n"
     b"\n"
     b"  If True\n"
     b"\n"
     b"  EndIf\n"
     b"EndFunction\n"),

    # ------------------------------------------------------------------
    # ECL (ecl)
    # ------------------------------------------------------------------
    ("ecl", "basic",
     [ECL_KW, ECL_KW_SECONDARY, ECL_KW_BLOCK, ECL_KW_TYPES, ECL_KW4, ECL_KW5, ECL_KW6,
      "-"],
     "-",
     b"/* block comment */\n"
     b"// line comment\n"
     b"/// doc line\n"
     b"/** doc block */\n"
     b"integer count := 10;\n"
     b"string10 name := 'abc';\n"
     b"string_20 other := 'x';\n"
     b"boolean flag := TRUE;\n"
     b"record rec := { string a };\n"
     b"x := 1.5;\n"
     b"y := 0x1f;\n"
     b"str := \"double \\\" quoted\";\n"
     b"u := \"unterminated\n"
     b"ch := 'a';\n"
     b"chq := u'a';\n"
     b"vstr := @\"verbatim \"\" string\";\n"
     b"z := uuid 12345678-1234-1234-1234-1234567890ab;\n"
     b"found = /ab+c/g;\n"
     b"w := abs(x);\n"
     b"v := utf8(blob);\n"),

    # Word-buffer boundary: 1,000-byte identifier collection
    # (s[1000]) in both the identifier and doxygen paths.
    ("ecl", "word_buffer_boundary",
     [ECL_KW, ECL_KW_SECONDARY, ECL_KW_BLOCK, ECL_KW_TYPES, ECL_KW4, ECL_KW5, ECL_KW6,
      "-"],
     "-",
     b"import " + b"m" * 1_050 + b";\n"
     b"string " + b"x" * 120 + b" = 'a';\n"
     b"boolean short;\n"),

    ("ecl", "doxygen",
     [ECL_KW, ECL_KW_SECONDARY, ECL_KW_BLOCK, ECL_KW_TYPES, ECL_KW4, ECL_KW5, ECL_KW6,
      "-"],
     "-",
     b"/**\n"
     b" * @param x the value\n"
     b" * @return the result\n"
     b" * @unknown_tag note\n"
     b" * @param: colon\n"
     b" * @param*/\n"
     b" */\n"
     b"function f(x) { }\n"
     b"/// @param y first\n"
     b"/// @notags\n"
     b"/** @short desc */\n"),

    ("ecl", "preproc_regex",
     [ECL_KW, ECL_KW_SECONDARY, ECL_KW_BLOCK, ECL_KW_TYPES, ECL_KW4, ECL_KW5, ECL_KW6,
      "-"],
     "-",
     b"#option first\n"
     b"#store 'x' \\\n"
     b"#continued line\n"
     b"#one two three\n"
     b"x = /regex/gi after assignment\n"
     b"if a, b = /re2/, c\n"),

    ("ecl", "folding",
     [ECL_KW, ECL_KW_SECONDARY, ECL_KW_BLOCK, ECL_KW_TYPES, ECL_KW4, ECL_KW5, ECL_KW6,
      "-"],
     "fold=1",
     b"#region top\n"
     b"record r {\n"
     b"  integer a;\n"
     b"  string b;\n"
     b"}\n"
     b"ifblock ib\n"
     b"  x := 1;\n"
     b"end\n"
     b"#endregion\n"
     b"//{ box comment\n"
     b"code\n"
     b"//}\n"
     b"/* multi\n"
     b"   line */\n"
     b"macro m\n"
     b"endmacro\n"
     b"a := [1, 2];\n"
     b"b := (1, 2);\n"),

    # ------------------------------------------------------------------
    # OPAL (opal)
    # ------------------------------------------------------------------
    ("opal", "basic",
     [OPAL_KW, OPAL_SORTS, "-", "-"], "-",
     b"-- a line comment\n"
     b"--not a comment\n"
     b"--\ttab comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"fun main = putStr \"hello\"\n"
     b"and sort keywords here\n"
     b"true false notabool\n"
     b"123 456 007\n"
     b"\"string \\\" quoted\"\n"
     b"\"even\\\\backslash\"\n"
     b"( ) [ ] { }\n"
     b"x - y\n"
     b"$unknown$\n"),

    ("opal", "comments_strings",
     [OPAL_KW, OPAL_SORTS, "-", "-"], "-",
     b"-- ok comment\n"
     b"--\n"
     b"- not comment\n"
     b"/x not comment\n"
     b"\"simple\"\n"
     b"\"esc \\\" quote\"\n"
     b"\"multi\\\\line\"\n"
     b"\"unterminated\n"
     b"after\"\n"),

    # ------------------------------------------------------------------
    # Nix (nix)
    # ------------------------------------------------------------------
    ("nix", "basic",
     [NIX_KW1, NIX_KW2, NIX_KW3, NIX_KW4], "-",
     b"# comment line\n"
     b"let\n"
     b"  x = 1;\n"
     b"  name = \"hello\";\n"
     b"  msg = \"hi ${name}!\"\n"
     b"in\n"
     b"rec {\n"
     b"  a = 1.5;\n"
     b"  b = \"pre ${x} post\";\n"
     b"  c = ./file.nix;\n"
     b"  d = <nixpkgs/lib>;\n"
     b"  e = ~/config;\n"
     b"  f = assert true; 1;\n"
     b"  inherit x;\n"
     b"}\n"),

    ("nix", "multiline",
     [NIX_KW1, NIX_KW2, NIX_KW3, NIX_KW4], "-",
     b"s = ''\n"
     b"  plain ''$notinterp\n"
     b"  esc '''quote'''\n"
     b"  esc ''\\n newline\n"
     b"  interp ${x}\n"
     b"  dollar $$lit\n"
     b"'';\n"
     b"t = \"a \\\" b \\\\ c \\n $d\"\n"
     b"u = \"unterminated\n"
     b"v = ''\n"
     b"  two\n"
     b"''\n"),

    ("nix", "paths_keys",
     [NIX_KW1, NIX_KW2, NIX_KW3, NIX_KW4], "-",
     b"{ config, pkgs }:\n"
     b"{ lib, stdenv, fetchurl }:\n"
     b"stdenv.mkDerivation rec {\n"
     b"  pname = \"hello\";\n"
     b"  version = \"2.12\";\n"
     b"  src = fetchurl {\n"
     b"    url = \"mirror://x/${pname}-${version}.tar.gz\";\n"
     b"  };\n"
     b"  imports = [ ./hardware.nix ];\n"
     b"  path1 = /absolute/path;\n"
     b"  path2 = a/b/c;\n"
     b"  path3 = notapath;\n"
     b"  x = import <nixpkgs> {};\n"
     b"  y = builtins.toString 1;\n"
     b"  z = runCommand \"x\" {} \"\";\n"
     b"}\n"),

    ("nix", "folding",
     [NIX_KW1, NIX_KW2, NIX_KW3, NIX_KW4], "fold=1",
     b"{\n"
     b"  a = { b = 1; };\n"
     b"  list = [ 1 2 (3) ];\n"
     b"  /* comment\n"
     b"     spans lines */\n"
     b"  m = ''\n"
     b"    multi\n"
     b"  '';\n"
     b"  nested = { x = { y = 1; }; };\n"
     b"}\n"),

    # ------------------------------------------------------------------
    # ABAQUS (abaqus)
    # ------------------------------------------------------------------
    ("abaqus", "basic", ["-", "-", "-", "-"], "-",
     b"** header comment\n"
     b"*HEADING\n"
     b"   model title line\n"
     b"*NODE, NSET=ALL\n"
     b"1, 0.0, 0.0, 0.0\n"
     b"2, 1.0, 0., 1.\n"
     b"*ELEMENT, TYPE=C3D8, ELSET=BLOCK\n"
     b"1, 1, 2, 3, 4\n"
     b"** a bad keyword character flags the rest of the line\n"
     b"*STEP; NLGEOM=ON\n"
     b"*MATERIAL, NAME=STEEL\n"
     b"*ELASTIC, TYPE=ISOTROPIC\n"
     b"2.1E5, 0.3\n"
     b"-1.5, +2.5e-3\n"
     b"*BOUNDARY\n"
     b"node_set, 1, 3, 1.0\n"
     b"'set name'\n"
     b"\"data string\"\n"
     b"plain words without commas\n"),

    # Command-word boundary: the reference collects *commands into a
    # 256-byte buffer (word[256]).
    ("abaqus", "word_buffer_boundary", ["-", "-", "-", "-"], "-",
     b"*" + b"c" * 300 + b", value=1\n"
     b"*step\n"
     b"*end step\n"),

    ("abaqus", "folding", ["-", "-", "-", "-"], "fold=1;fold.compact=1",
     b"** input deck\n"
     b"*STEP\n"
     b"*STATIC\n"
     b"1, 1.0\n"
     b"*BOUNDARY\n"
     b"node, 1, 1, 1.0\n"
     b"*END STEP\n"
     b"** standalone comment\n"
     b"*PART, NAME=PART-1\n"
     b"*NODE\n"
     b"1, 0., 0., 0.\n"
     b"*END PART\n"
     b"*ASSEMBLY\n"
     b"*END ASSEMBLY\n"
     b"*INSTANCE, NAME=I1\n"
     b"*END INSTANCE\n"),

    # ------------------------------------------------------------------
    # Error list (errorlist)
    # ------------------------------------------------------------------
    ("errorlist", "basic", ["-", "-", "-", "-"], "-",
     b"Default 0 text\n"
     b"  File \"x.err\", line 2\n"
     b"ScintillaGTKAccessible.cxx:153:13: warning: Deprecated pre-processor symbol, replace with\n"
     b"LexErrorList.cxx(15): fatal error C1083: Cannot open include file: 'ILexer.h'\n"
     b"PlatQt.obj : error LNK2019: unresolved external symbol referenced in function\n"
     b"NMAKE : fatal error U1077: 'link.EXE' : return code '0x460'\n"
     b"packerunitPas.pas(22) Error: Unknown directive: 'functixon'\n"
     b">pwd\n"
     b"Error E2378 oddEven.c 16: For statement missing ; in function main()\n"
     b"Bareword found where operator expected at LexMMIXAL.cxx line 1, near \"// Scintilla\"\n"
     b"   at ExceptionTrace.Program.f4() in C:\\Ivan\\dev\\Program.cs:line 18\n"
     b"last token read: `result' at line 40 in file `Test.lua'\n"
     b"IsAWordChar\tLexMMIXAL.cxx\t/^static inline bool IsAWordChar(const int ch) {$/;\"\tf\tfile:\n"
     b"!\t\tGdkColor white = { 0, 0xFFFF, 0xFFFF, 0xFFFF};\n"
     b"+    <PlatformToolset>v142</PlatformToolset>\n"
     b"-    <PlatformToolset>v141</PlatformToolset>\n"
     b"--- a/win32/SciTE.vcxproj\tFri Jan 31 12:23:51 2020 +1100\n"
     b"Fatal error: Call to undefined function: foo() in example.php on line 11\n"
     b"Line 11, file c:\\fortran90\\codigo\\demo.f90\n"
     b"Error 71 at (17:teste.f90) : The program unit has no name\n"
     b"fortcom: Error: shf.f90, line 5602: This name does not have ...\n"
     b"cf90-113 f90fe: ERROR SHF3D, File = shf.f90, Line = 1101, Column = 19\n"
     b"line 8 column 1 - Error: unexpected </head> in <meta>\n"
     b"\tat MethodName>(FileName.java:33)\n"
     b"In file included from /usr/include/gtk-2.0/gtk/gtkobject.h:37,\n"
     b"echoer153.sh: line 22: [: missing `]'\n"
     b"  236 | void            gtk_type_init   (GTypeDebugFlags    debug_flags);\n"
     b"      |                                                                ^\n"
     b"c:\\mydir\\file.txt: 12: message here\n"),

    ("errorlist", "value_separate",
     ["-", "-", "-", "-"], "lexer.errorlist.value.separate=1",
     b"ScintillaGTKAccessible.cxx:153:13: warning: Deprecated pre-processor symbol\n"
     b"test.c:42: undefined reference to `foo'\n"
     b"src/lex.cpp:9: error: expected ';' before '}' token\n"
     b"D:\\proj\\main.c(7): warning C4996: 'strcpy'\n"
     b"not a gcc line at all\n"),

    ("errorlist", "escape_sequences",
     ["-", "-", "-", "-"], "lexer.errorlist.escape.sequences=1",
     b"Escape Sequence 23\n"
     b"\x1b[K\n"
     b"Escape Sequence Unknown 24\n"
     b"\x1b[1n\n"
     b"Escape Sequence Colour 40\n"
     b"Colour 0 is 40\n"
     b"\x1b[32m\n"
     b"Colour 32 (Green)\x1b[0m\n"
     b"\x1b[1;32m\n"
     b"Colour 32 (Green) + Bold\x1b[0m\n"
     b"\x1b[92m\n"
     b"Colour 92 (Bright Green)\x1b[0m\n"
     b"\x1b[1;36m\n"
     b"Colour 36 (Cyan) + Bold\x1b[0m\n"
     b"Check short reset after colour\n"
     b"41\x1b[0m\n"),

    # ------------------------------------------------------------------
    # LaTeX (latex)
    # ------------------------------------------------------------------
    ("latex", "basic", ["-", "-", "-", "-"], "-",
     b"% plain comment\n"
     b"\\documentclass[12pt]{article}\n"
     b"\\usepackage{amsmath}\n"
     b"\\begin{document}\n"
     b"Text with \\emph{emphasis} and \\textbf{bold}.\n"
     b"Inline math $a + b = c$ continues.\n"
     b"\\begin{equation}\n"
     b"  E = mc^2\n"
     b"\\end{equation}\n"
     b"$$\n"
     b"old display math\n"
     b"$$\n"
     b"\\[\n"
     b"bracket display\n"
     b"\\]\n"
     b"Inline paren \\(x + y\\) ends here.\n"
     b"\\newcommand{\\foo}{bar}\n"
     b"\\begin{verbatim}\n"
     b"raw \\text $dollar %pct\n"
     b"\\end{verbatim}\n"
     b"\\verb|raw pipe \\backslash|\n"
     b"\\begin{comment}\n"
     b"a comment env\n"
     b"\\end{comment}\n"
     b"\\begin{math}\n"
     b"mathenv mode content\n"
     b"\\end{math}\n"
     b"\\begin{align}\n"
     b"aligned\n"
     b"\\end{align}\n"
     b"Escaped specials \\% \\& \\_ \\# and math \\$ end.\n"
     b"backslash at end \\",
     ),

    ("latex", "bad_tags_and_math",
     ["-", "-", "-", "-"], "-",
     b"good \\begin{itemize} tag\n"
     b"bad tag \\begin{oops\n"
     b"after bad tag\n"
     b"\\begin{equation}\n"
     b"\\end{equation}\n"
     b"$ \\text{$a$} mixed $\n"
     b"\\end{unknown}\n"
     b"\\begin{lstlisting}\n"
     b"code lines\n"
     b"\\end{lstlisting}\n"
     b"\\verb*star delim*\n"
     b"trailing percent % comment to eol\n"),

    ("latex", "folding", ["-", "-", "-", "-"], "fold=1",
     b"\\part{One}\n"
     b"\\section{Intro}\n"
     b"\\begin{itemize}\n"
     b"\\item a\n"
     b"\\end{itemize}\n"
     b"\\subsection{Sub}\n"
     b"\\begin{center}\n"
     b"\\chapter{C}\n"
     b"\\begin{quote}\n"
     b"text\n"
     b"\\end{quote}\n"
     b"\\end{center}\n"
     b"\\section{Second}\n"
     b"\\begin{verbatim}\n"
     b"no fold here\n"
     b"\\end{verbatim}\n"),

    # ------------------------------------------------------------------
    # MySQL (mysql)
    # ------------------------------------------------------------------
    ("mysql", "basic",
     [MYSQL_KW_MAJOR, MYSQL_KW_KEYWORDS, MYSQL_KW_OBJECTS, MYSQL_KW_FUNCTIONS,
      MYSQL_KW_SYSVARS, MYSQL_KW_PROC, MYSQL_KW_USER1, MYSQL_KW_USER2], "-",
     b"-- line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"SELECT id, `name`, COUNT(*) AS total FROM `orders`\n"
     b"  WHERE created > NOW() - INTERVAL 7 DAY AND status IN ('new', 'paid')\n"
     b"  GROUP BY id HAVING COUNT(*) > 5 ORDER BY total DESC LIMIT 10;\n"
     b"# hash comment\n"
     b"SET @@sql_mode = 'STRICT_TRANS_TABLES';\n"
     b"SET @user_var = 42;\n"
     b"SELECT @@autocommit;\n"
     b"SELECT @@unknown_variable FROM DUAL;\n"
     b"CREATE TABLE IF NOT EXISTS `items` (\n"
     b"  id INT PRIMARY KEY AUTO_INCREMENT,\n"
     b"  price DECIMAL(10,2) NOT NULL DEFAULT 0.00\n"
     b") ENGINE=InnoDB;\n"
     b"SELECT database(), schema(), version();\n"
     b"INSERT INTO items (id, price) VALUES (1, 9.99), (2, .5);\n"
     b"SELECT 1.5e10, 0x1F, -3.2E-4;\n"
     b"SELECT 'it''s quoted', \"double \"\"quoted\"\"\", 'escaped \\' quote';\n"
     b"CALL do_stuff(10, 'x');\n"
     b"DECLARE cur CURSOR FOR SELECT id FROM t;\n"
     b"SELECT columns, constraints, events, triggers, views FROM information_schema;\n"
     b"DECLARE CONTINUE HANDLER FOR SQLEXCEPTION SET @x = 1;\n"
     b"SELECT connection_admin, binlog_admin, super FROM privs;\n"
     b"SELECT <{placeholder}> FROM t;\n"
     b"SELECT a <=> b, x !, y := 1;\n"),

    ("mysql", "hidden_commands",
     [MYSQL_KW_MAJOR, MYSQL_KW_KEYWORDS, MYSQL_KW_OBJECTS, MYSQL_KW_FUNCTIONS,
      MYSQL_KW_SYSVARS, MYSQL_KW_PROC, MYSQL_KW_USER1, MYSQL_KW_USER2], "-",
     b"/*!40101 SET @saved_cs_client = @@character_set_client */;\n"
     b"/*!40103 SET TIME_ZONE='+00:00' */;\n"
     b"SELECT /* normal comment */ 1;\n"
     b"/*!50705 select hidden from inside */;\n"
     b"SELECT 1 /* trailing hidden\n"
     b"still hidden! */;\n"
     b"/*!40101 SET character_set_client = utf8 */;\n"),

    ("mysql", "folding",
     [MYSQL_KW_MAJOR, MYSQL_KW_KEYWORDS, MYSQL_KW_OBJECTS, MYSQL_KW_FUNCTIONS,
      MYSQL_KW_SYSVARS, MYSQL_KW_PROC, MYSQL_KW_USER1, MYSQL_KW_USER2],
     "fold=1;fold.compact=1;fold.comment=1",
     b"-- {\n"
     b"CREATE PROCEDURE p()\n"
     b"BEGIN\n"
     b"  DECLARE i INT;\n"
     b"  IF i > 0 THEN\n"
     b"    SELECT i;\n"
     b"  ELSEIF i < 0 THEN\n"
     b"    SET i = 0;\n"
     b"  END IF;\n"
     b"  WHILE i < 10 DO\n"
     b"    SET i = i + 1;\n"
     b"  END WHILE;\n"
     b"  CASE i\n"
     b"    WHEN 1 THEN SELECT 'one';\n"
     b"    ELSE SELECT 'other';\n"
     b"  END CASE;\n"
     b"END\n"
     b"-- }\n"
     b"SELECT (1 + 2) * 3;\n"
     b"-- fold comment without braces\n"
     b"/*! hidden command folds too */\n"
     b"/* multi\n"
     b"   line comment */\n"),

    # ------------------------------------------------------------------
    # OScript (oscript)
    # ------------------------------------------------------------------
    ("oscript", "basic",
     [OSCRIPT_KW, OSCRIPT_CONSTANTS, OSCRIPT_OPERATORS, OSCRIPT_TYPES,
      OSCRIPT_FUNCTIONS, OSCRIPT_OBJECTS], "-",
     b"// line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"#ifdef DOC\n"
     b"this is a doc comment\n"
     b"#endif\n"
     b"function Integer add(Integer a, Integer b)\n"
     b"    return a + b\n"
     b"end\n"
     b"String s = 'it''s quoted'\n"
     b"String t = \"doub\"\"le\"\n"
     b"Integer n = 1.23E+4\n"
     b"Integer m = -5e-3\n"
     b"Float pi = 3.14\n"
     b"$globalVar = 1\n"
     b"$$threadGlobal = 2\n"
     b"if x eq 1 and y ge 2 or z ne 3\n"
     b"    echo(\"hello\")\n"
     b"end\n"
     b"switch value\n"
     b"    case 1:\n"
     b"        break\n"
     b"    default:\n"
     b"        break\n"
     b"end\n"
     b"repeat\n"
     b"    n = n + 1\n"
     b"until n gt 10\n"
     b"label:\n"
     b"goto label\n"
     b"Date d = Capilog.Something\n"
     b"Object o = noobject.Member\n"
     b"String u = undefined\n"
     b"Boolean b = true\n"
     b"Datatype dt = datatypename(o)\n"
     b"#ifdef FEATURE\n"
     b"Integer hidden = 0\n"
     b"#endif\n"),

    ("oscript", "folding",
     [OSCRIPT_KW, OSCRIPT_CONSTANTS, OSCRIPT_OPERATORS, OSCRIPT_TYPES,
      OSCRIPT_FUNCTIONS, OSCRIPT_OBJECTS],
     "fold=1;fold.compact=1;fold.comment=1;fold.preprocessor=1",
     b"// comment\n"
     b"/* block comment\n"
     b"   spanning lines */\n"
     b"function outer(Integer a)\n"
     b"    if a gt 0\n"
     b"        for i = 1, 10\n"
     b"            echo(i)\n"
     b"        end\n"
     b"    else\n"
     b"        while a lt 10\n"
     b"            a = a + 1\n"
     b"        end\n"
     b"    end\n"
     b"end\n"
     b"repeat\n"
     b"    a = a - 1\n"
     b"until a eq 0\n"
     b"switch a\n"
     b"    case 1:\n"
     b"        break\n"
     b"end\n"
     b"#ifdef OUTER\n"
     b"#ifdef INNER\n"
     b"#endif\n"
     b"#endif\n"
     b"// comment run one\n"
     b"// comment run two\n"
     b"// comment run three\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # DataFlex (dataflex)
    # ------------------------------------------------------------------
    ("dataflex", "basic",
     [DATAFLEX_KW, DATAFLEX_SCOPE_OPEN, DATAFLEX_SCOPE_CLOSE, DATAFLEX_OPERATORS], "-",
     b"// line comment\n"
     b"#REM preprocessor remark line\n"
     b"#COMMAND replace command\n"
     b'Move "hello world" To sGreeting\n'
     b"Showln 'it''s quoted'\n"
     b"Integer iCount\n"
     b"If iCount gt 10 Move True To bValid\n"
     b"For iCount From 1 To 10\n"
     b'    Showln "counting"\n'
     b"Loop\n"
     b"Repeat\n"
     b'    Move (Repeat("d", 5)) To sFoo\n'
     b"Until iCount > 10\n"
     b"customer.date and file.end_class\n"
     b"Variable = Value + 42\n"
     b"$01FF hex and |CI$22a inline\n"
     b"{ MetaTag #BeginSection }\n"
     b"!iCode\n"
     b'x!"y ends the quote at eol\n'
     b"5.5e-3 and 1.2E+4 numbers\n"
     b"/ImageFile this is an image line\n"
     b"/* terminates the image\n"),

    ("dataflex", "strings_and_states",
     [DATAFLEX_KW, DATAFLEX_SCOPE_OPEN, DATAFLEX_SCOPE_CLOSE, DATAFLEX_OPERATORS], "-",
     b'"double quoted with ""doubling""\'\n'
     b"'single quoted with ''doubling''\"\n"
     b"open 'first then \"second on the same line\n"
     b'"still open at the end of the line\n'
     b"next line back to default\n"
     b"struct while begin end_struct loop\n"
     b"Repeat (Repeat(\"d\", 5)) not first on line\n"),

    ("dataflex", "folding",
     [DATAFLEX_KW, DATAFLEX_SCOPE_OPEN, DATAFLEX_SCOPE_CLOSE, DATAFLEX_OPERATORS],
     "fold=1;fold.compact=1;fold.comment=1;fold.preprocessor=1",
     b"Procedure DoSomething\n"
     b"    Integer iCounter\n"
     b"    For iCounter From 1 To 10\n"
     b'        Showln "counting"\n'
     b"    Loop\n"
     b"End_Procedure\n"
     b"// first comment line\n"
     b"// second comment line\n"
     b"// third comment line\n"
     b"Move 1 To iAfter\n"
     b"#COMMAND outer\n"
     b"#HEADER\n"
     b"#ENDHEADER\n"
     b"#ENDCOMMAND\n"
     b"{ Meta #BeginSection }\n"
     b"{ Meta #EndSection }\n"
     b"/Image\n"
     b"/* done with the image\n"),

    # ------------------------------------------------------------------
    # Progress 4GL (abl)
    # ------------------------------------------------------------------
    ("abl", "basic",
     [ABL_KW, ABL_KW_BLOCK_START, ABL_KW_BLOCK_ANY, ABL_TASKMARKERS], "-",
     b"// @ used in the non-annotation sense\n"
     b'display "test" @ field.\n'
     b"\n"
     b"// [ used in the non-annotation sense\n"
     b"a[b] = 12\n"
     b"\n"
     b"// source annotation examples\n"
     b"@sourceannotation\n"
     b"\t@source-annotation()\n"
     b'@source_annotation(prop = "abc")\n'
     b"\n"
     b"// typed annotation examples\n"
     b"[typedannotation]\n"
     b"\t[typed-annotation()]\n"
     b'[typed_annotation(prop = "abc")]\n'
     b"\n"
     b"// not an annotation because it is not the first non-whitespace char\n"
     b"bad   @notannotation\n"
     b"  bad   [notannotation]\n"
     b"\n"
     b"// TODO task marker in a line comment\n"
     b"// FIXME fix this\n"
     b"\n"
     b"/* block comment */\n"
     b"/* nested /* block */ comment */\n"
     b'DISPLAY "this line of code is a test".\n'
     b"&GLOBAL DEFINE something 1\n"),

    ("abl", "compound_identifiers",
     [ABL_KW, ABL_KW_BLOCK_START, ABL_KW_BLOCK_ANY, ABL_TASKMARKERS], "-",
     b"DEFINE VARIABLE obj1 AS Progress.Lang.Object.\n"
     b"DEFINE VARIABLE obj2 AS OBJECT.\n"
     b"DEFINE VARIABLE obj3 AS Object2.\n"
     b"DISPLAY customer.name.\n"
     b"DISPLAY sports.customer.name.\n"
     b"DISPLAY name.\n"
     b"DISPLAY customer.cust-num.\n"
     b"DISPLAY _user._user-id.\n"
     b"DISPLAY sports.-address.\n"
     b"MESSAGE customer.name:VISIBLE.\n"
     b"RUN dir1/dir2/myprocedure.p.\n"
     b"USING System.Windows.Forms.*.\n"
     b"forward = 1.\n"),

    ("abl", "folding",
     [ABL_KW, ABL_KW_BLOCK_START, ABL_KW_BLOCK_ANY, ABL_TASKMARKERS],
     "fold=1",
     b"define variable i as integer no-undo.\n"
     b"\n"
     b"do i = 1 to 10:\n"
     b"  display i.\n"
     b"end.\n"
     b"\n"
     b"if i > 5 then do:\n"
     b'  message "big".\n'
     b"end.\n"
     b"\n"
     b"procedure showit:\n"
     b'  display "it".\n'
     b"end procedure.\n"
     b"\n"
     b"for each customer no-lock:\n"
     b"  display customer.name.\n"
     b"end.\n"
     b"\n"
     b"/* multi\n"
     b"   line\n"
     b"   comment */\n"
     b'display "done".\n'),

    # ------------------------------------------------------------------
    # PowerPro (powerpro)
    # ------------------------------------------------------------------
    ("powerpro", "basic",
     [POWERPRO_KW1, POWERPRO_KW2, POWERPRO_KW3, POWERPRO_KW4], "-",
     b"// line comment\n"
     b"/* block comment\n"
     b"   spanning lines */\n"
     b"; legacy comment line\n"
     b";; double semicolon comment\n"
     b'win.debug("hello world")\n'
     b"for i = 1 to 10\n"
     b"  total = total + i\n"
     b"endfor\n"
     b"if x > 5\n"
     b"  x = 0\n"
     b"endif\n"
     b"function myfunc(a, b)\n"
     b'  local v = "double \\" quoted"\n'
     b"  return 'single \\' quoted'\n"
     b"@mylabel\n"
     b'  u = ?"verbatim string"\n'
     b"  v = ?#alternate quote#\n"
     b"3.14 and .5 are numbers\n"
     b";;+ continued line\n"
     b"  continued more\n"
     b's = "unterminated\n'
     b"x = y\n"),

    # Word-buffer boundary: the reference collects identifiers into
    # a 1,000-byte buffer (identifier[1000]) and words into 100-byte
    # buffers in the function path.
    ("powerpro", "word_buffer_boundary",
     [POWERPRO_KW1, POWERPRO_KW2, POWERPRO_KW3, POWERPRO_KW4], "-",
     b"macro " + b"m" * 1_050 + b" 100\n"
     b"endmacro\n"
     b"rawstr = \'" + b"x" * 120 + b"\'\n"),

    ("powerpro", "folding",
     [POWERPRO_KW1, POWERPRO_KW2, POWERPRO_KW3, POWERPRO_KW4],
     "fold=1;fold.comment=1",
     b"for i = 1 to 10\n"
     b"  x = x + i\n"
     b"endfor\n"
     b"if x > 10 do\n"
     b"  y = 2\n"
     b"endif\n"
     b"function one\n"
     b"  a = 1\n"
     b"function two\n"
     b"  b = 2\n"
     b"@mylabel\n"
     b"  c = 3\n"
     b"/* comment block\n"
     b"   continues here */\n"
     b"if single line if\n"
     b"  z = 1\n"),

    # ------------------------------------------------------------------
    # Clarion (clarion, clarionnocase)
    # Numeric-constant boundary: the reference buffers the numeric
    # constant into a 512-byte buffer (cNumericString[512]) to test for
    # a decimal point; the point beyond byte 511 of a longer constant
    # is cut off, so the reference styles a real constant as an
    # integer. The word entries below pin the statement/label buffers
    # (512) whose truncation is not observable.
    ("clarion", "numeric_buffer_boundary",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS],
     "-",
     b"x = " + b"1" * 550 + b"." + b"5" * 50 + b"\n"
     b"y = " + b"2" * 600 + b"\n"
     b"z = 3.5\n"),

    ("clarion", "word_buffer_boundary",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS],
     "-",
     b"  CODE\n"
     b"  " + b"s" * 600 + b" = 1\n"
     b"  IF " + b"w" * 120 + b" = 2\n"
     b"  END\n"),

    # ------------------------------------------------------------------
    ("clarion", "basic",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS], "-",
     b"MyProgram PROCEDURE\n"
     b"  MAP\n"
     b"    Foo PROCEDURE(STRING sName)\n"
     b"  END\n"
     b"  CODE\n"
     b"    Message('Hello ''World')\n"
     b"    IF CLIP(sName) = 'Smith'\n"
     b"      sName = EQU:NAME\n"
     b"      flag = TRUE\n"
     b"      BIND(sName)\n"
     b"      IF EOF(FileQ) THEN BREAK.\n"
     b"    END\n"
     b"    x = 10.5\n"
     b"    y = 0FFH\n"
     b"    dt = @D1\n"
     b"    amt = @N10.2\n"
     b"    ?EQUATE VALUE 42\n"
     b"CHAIN at column one\n"
     b"COMPILE at column one\n"
     b"9invalid column one\n"
     b"    ! comment line\n"
     b"    | another comment\n"
     b"* star comment at column one\n"),

    ("clarion", "folding",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS],
     "fold=1;fold.compact=1",
     b"  MAP\n"
     b"Foo PROCEDURE\n"
     b"    LOOP\n"
     b"      IF x = 1\n"
     b"        BREAK\n"
     b"      END\n"
     b"    END\n"
     b"    WINDOW WINDOW1\n"
     b"    END\n"
     b"  END\n"),

    # Same keyword lists, but the keywords appear in lower and mixed case:
    # the `clarionnocase` variant upper-cases identifiers before the word
    # list lookups, so they still classify.
    ("clarionnocase", "basic",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS], "-",
     b"myprogram procedure\n"
     b"  map\n"
     b"    foo procedure(string sname)\n"
     b"  end\n"
     b"  code\n"
     b"    message('hello ''world')\n"
     b"    if clip(sname) = 'smith'\n"
     b"      sname = equ:name\n"
     b"      flag = true\n"
     b"      bind(sname)\n"
     b"      if eof(fileq) then Break.\n"
     b"    end\n"
     b"    x = 10.5\n"
     b"    y = 0ffh\n"
     b"    dt = @d1\n"
     b"    ?equate value 42\n"
     b"chain at column one\n"
     b"compile at column one\n"
     b"9invalid column one\n"
     b"    ! comment line\n"
     b"    | another comment\n"
     b"* star comment at column one\n"),

    ("clarionnocase", "folding",
     [CLW_KW, CLW_COMPILER_DIRECTIVES, CLW_RUNTIME_EXPRESSIONS, CLW_BUILTIN_PROCS,
      CLW_STRUCTS_DATATYPES, CLW_ATTRIBUTES, CLW_STANDARD_EQUATES, CLW_RESERVED_LABELS],
     "fold=1;fold.compact=1",
     b"  map\n"
     b"foo procedure\n"
     b"    loop\n"
     b"      if x = 1\n"
     b"        break\n"
     b"      end\n"
     b"    end\n"
     b"    window window1\n"
     b"    end\n"
     b"  end\n"),

    # --- Progress / ABL (abl) ---

    # Word-buffer boundary (and the first fixture group for the
    # lexer): the reference collects identifiers into a 1,000-byte
    # buffer (s[1000]); keywords from the corpus SciTE.properties.
    ("abl", "word_buffer_boundary",
     ["as define display message name object progress run using variable visible",
      "-", "-", "-"],
     "-",
     b"define variable " + b"m" * 1_050 + b" as integer no-undo.\n"
     b"define variable " + b"x" * 120 + b" as character.\n"
     b"message \"hi\".\n"),

    # --- Visual Prolog (visualprolog) ---

    # Line-buffer boundary: the reference collects identifiers into a
    # 1,000-byte stack buffer (s[1000] in the verbatim-string /
    # identifier collection path); these tokens exceed it, pinning the
    # observable behaviour past the clamp.
    ("visualprolog", "word_buffer_boundary",
     [VP_MAJOR_KW, VP_MINOR_KW, VP_DIRECTIVE_KW, VP_DOC_KW],
     "-",
     b"class " + b"v" * 1_100 + b"\n"
     b"clauses\n"
     b"    " + b"W" * 1_050 + b"() :- " + b"x" * 999 + b".\n"),

    ("visualprolog", "basic",
     [VP_MAJOR_KW, VP_MINOR_KW, VP_DIRECTIVE_KW, VP_DOC_KW],
     "-",
     b"implement main\n"
     b"\n"
     b"#include \"vipincludes.pack\"\n"
     b"#unknowndirective\n"
     b"\n"
     b"constants\n"
     b"    version = \"1.0\".\n"
     b"\n"
     b"clauses\n"
     b"    run() :-\n"
     b"        stdio::write(\"Hello\\n\"),\n"
     b"        X = 42,\n"
     b"        Y = 0x1F,\n"
     b"        Z = _Anon,\n"
     b"        try catchSomething() catch _ do fail end try.\n"
     b"\n"
     b"end implement main\n"),

    ("visualprolog", "comments_and_docs",
     [VP_MAJOR_KW, VP_MINOR_KW, VP_DIRECTIVE_KW, VP_DOC_KW],
     "-",
     b"% @short this is the short description\n"
     b"% @detail and the details here\n"
     b"% @unknown is not a doc keyword\n"
     b"% plain line comment\n"
     b"\n"
     b"/* block comment\n"
     b"   with nesting /* inner */ still going\n"
     b"*/\n"
     b"% after the block\n"),

    ("visualprolog", "strings_and_verbatim",
     [VP_MAJOR_KW, VP_MINOR_KW, VP_DIRECTIVE_KW, VP_DOC_KW],
     "-",
     b"S = \"quoted with \\n and \\t escapes\",\n"
     b"B = \"bad \\q escape\",\n"
     b"U = \"unicode \\u0041 and bad \\uZZ\",\n"
     b"V = @\"verbatim \"\"quoted\"\" text\",\n"
     b"W = @<tagged <content> here>,\n"
     b"E = \"unterminated\n"
     b"next line default\n"),

    ("visualprolog", "embedded_and_fold",
     [VP_MAJOR_KW, VP_MINOR_KW, VP_DIRECTIVE_KW, VP_DOC_KW],
     "fold=1",
     b"domains\n"
     b"    dom = {alpha,\n"
     b"           beta,\n"
     b"           gamma}.\n"
     b"\n"
     b"clauses\n"
     b"    run() :-\n"
     b"        D = [| string |],\n"
     b"        N = {| placeholder |}:name,\n"
     b"        write(D, N).\n"),

    # --- Dart (dart) ---

    ("dart", "basic",
     [DART_PRIMARY_KW, DART_SECONDARY_KW, DART_TERTIARY_KW, DART_TYPES_KW],
     "-",
     b"// A comment\n"
     b"/// A doc comment\n"
     b"class Greeter {\n"
     b"  final String name;\n"
     b"  Greeter(this.name);\n"
     b"  greet() => 'Hello, world!';\n"
     b"}\n"
     b"\n"
     b"void main() {\n"
     b"  var count = 42;\n"
     b"  double ratio = 3.14;\n"
     b"  int hex = 0x1F;\n"
     b"  print(\"count: ${count + 1}\");\n"
     b"}\n"),

    ("dart", "strings_and_interpolation",
     [DART_PRIMARY_KW, DART_SECONDARY_KW, DART_TERTIARY_KW, DART_TYPES_KW],
     "-",
     b"const a = 'single';\n"
     b"const b = \"double\";\n"
     b"const r = r'raw \\n string';\n"
     b"const rt = r'''raw\n"
     b"multiline''';\n"
     b"const t = \"\"\"triple\n"
     b"line\"\"\";\n"
     b"const e = 'escapes: \\x41\\u{1F600}\\n';\n"
     b"const name = 'world';\n"
     b"const i = 'hello $name and ${name.length} chars';\n"
     b"const bad = 'unterminated\n"
     b"const err = 'cost: $ ';\n"),

    ("dart", "symbols_and_metadata",
     [DART_PRIMARY_KW, DART_SECONDARY_KW, DART_TERTIARY_KW, DART_TYPES_KW],
     "-",
     b"@override\n"
     b"Widget build(BuildContext context) {\n"
     b"  return Container();\n"
     b"}\n"
     b"\n"
     b"@Deprecated('use new')\n"
     b"void old() {}\n"
     b"\n"
     b"const s = #symbol;\n"
     b"const op = #+;\n"
     b"final m = {'a': 1, 'b': 2};\n"
     b"f({int? x}) => x;\n"
     b"#!/usr/bin/env dart\n"
     b"main() {}\n"),

    ("dart", "folding",
     [DART_PRIMARY_KW, DART_SECONDARY_KW, DART_TERTIARY_KW, DART_TYPES_KW],
     "fold=1",
     b"import 'a.dart';\n"
     b"import 'b.dart';\n"
     b"\n"
     b"// comment group\n"
     b"// more comment\n"
     b"\n"
     b"void f() {\n"
     b"  /* block\n"
     b"     comment */\n"
     b"  var x = \"\"\"triple\n"
     b"  string\"\"\";\n"
     b"  if (x) {\n"
     b"    g();\n"
     b"  }\n"
     b"}\n"),

    # --- Modula-2/3 (modula) ---

    ("modula", "basic",
     [MODULA_KEYWORDS, MODULA_RESERVED, MODULA_OPERATORS, MODULA_PRAGMA_KEYS,
      MODULA_ESCAPE_CODES, MODULA_DOXYGENE_KEYS],
     "-",
     b"MODULE Hello;\n"
     b"\n"
     b"IMPORT IO;\n"
     b"\n"
     b"VAR\n"
     b"    name : TEXT;\n"
     b"    count : INTEGER;\n"
     b"\n"
     b"BEGIN\n"
     b"    IO.Put(\"Hello, world!\\n\");\n"
     b"    count := ABS(1 - 2);\n"
     b"END Hello.\n"),

    ("modula", "numbers_and_strings",
     [MODULA_KEYWORDS, MODULA_RESERVED, MODULA_OPERATORS, MODULA_PRAGMA_KEYS,
      MODULA_ESCAPE_CODES, MODULA_DOXYGENE_KEYS],
     "-",
     b"CONST\n"
     b"    a = 16_FF;\n"
     b"    b = 2_1010;\n"
     b"    bad = 1_1;\n"
     b"    c = 3.14;\n"
     b"    d = 1.0E+10;\n"
     b"    e = 10.0D-5;\n"
     b"    ch = 'A';\n"
     b"    nl = '\\n';\n"
     b"    oct = '\\101';\n"
     b"    badc = 'AB';\n"
     b"    badoct = '\\1';\n"
     b"    s = \"with \\t escape\";\n"
     b"    bads = \"\\z\";\n"),

    ("modula", "pragmas_and_doxygen",
     [MODULA_KEYWORDS, MODULA_RESERVED, MODULA_OPERATORS, MODULA_PRAGMA_KEYS,
      MODULA_ESCAPE_CODES, MODULA_DOXYGENE_KEYS],
     "-",
     b"<* INLINE *> PROCEDURE P();\n"
     b"BEGIN\n"
     b"    <* ASSERT TRUE *>\n"
     b"END P;\n"
     b"\n"
     b"(** @brief Does things.\n"
     b" *  @param x the value\n"
     b" *  @unknown not a doxygen key\n"
     b" *)\n"),

    ("modula", "folding",
     [MODULA_KEYWORDS, MODULA_RESERVED, MODULA_OPERATORS, MODULA_PRAGMA_KEYS,
      MODULA_ESCAPE_CODES, MODULA_DOXYGENE_KEYS],
     "fold=1",
     b"MODULE M;\n"
     b"\n"
     b"PROCEDURE P();\n"
     b"BEGIN\n"
     b"    IF TRUE THEN\n"
     b"        LOCK m DO\n"
     b"            EVAL 1;\n"
     b"        END;\n"
     b"    END;\n"
     b"END P;\n"
     b"\n"
     b"BEGIN\n"
     b"END M.\n"),

    # --- F# (fsharp) ---

    ("fsharp", "basic",
     [FS_KEYWORDS, FS_FUNCTIONS, FS_TYPES],
     "-",
     b"// F# line comment\n"
     b"(* stream\n"
     b"   comment *)\n"
     b"let x = 42\n"
     b"let s = \"hello\"\n"
     b"let c = 'A'\n"
     b"let f = 3.14\n"
     b"let hex = 0x1F\n"
     b"module M =\n"
     b"    let y = x + 1\n"
     b"    let fib n =\n"
     b"        match n with\n"
     b"        | 0 -> 0\n"
     b"        | 1 -> 1\n"
     b"        | _ -> fib (n - 1) + fib (n - 2)\n"
     b"    do printfn \"%d\" (fib 10)\n"),

    ("fsharp", "strings_and_formats",
     [FS_KEYWORDS, FS_FUNCTIONS, FS_TYPES],
     "-",
     b"let verbatim = @\"C:\\path\\to\\file\"\n"
     b"let raw = \"\"\"multi\n"
     b"line\"\"\"\n"
     b"let name = \"world\"\n"
     b"let interp = $\"hello {name}\"\n"
     b"let interpFmt = $\"{name,10}\"\n"
     b"let printfn1 = sprintf \"%d items %s\" 5 \"x\"\n"
     b"let fmt = sprintf \"%-10.3f\" 1.0\n"
     b"let bytearr = \"abc\"B\n"
     b"let bytechar = 'A'B\n"),

    ("fsharp", "directives_and_operators",
     [FS_KEYWORDS, FS_FUNCTIONS, FS_TYPES],
     "-",
     b"#light\n"
     b"#line 10 \"file.fs\"\n"
     b"#if DEBUG\n"
     b"let dbg = true\n"
     b"#endif\n"
     b"#! /usr/bin/env fsx\n"
     b"[<EntryPoint>]\n"
     b"let main _ = 0\n"
     b"let q = <@ x + 1 @>\n"
     b"let ``quoted ident`` = 1\n"
     b"let unit1 = ()\n"
     b"let list1 = []\n"
     b"let obj1 = System.String('c', 3)\n"),

    ("fsharp", "folding",
     [FS_KEYWORDS, FS_FUNCTIONS, FS_TYPES],
     "fold=1;fold.fsharp.preprocessor=1",
     b"open System\n"
     b"open System.Text\n"
     b"\n"
     b"// grouped comment\n"
     b"// continued comment\n"
     b"\n"
     b"(* multi\n"
     b"   line\n"
     b"   comment *)\n"
     b"\n"
     b"#if DEBUG\n"
     b"let dbg = 1\n"
     b"#endif\n"
     b"\n"
     b"let f x =\n"
     b"    if x then\n"
     b"        1\n"
     b"    else\n"
     b"        0\n"),

    # --- gdscript ---

    ("gdscript", "basic",
     [GD_KW, "-", "-", "-"],
     "-",
     b"extends Node2D\n"
     b"class_name Player\n"
     b"\n"
     b"# line comment\n"
     b"## block comment\n"
     b"var score = 42\n"
     b"var ratio = 3.14\n"
     b"var hex = 0x1F\n"
     b"var bin = 0b1010\n"
     b"var oct = 0o712\n"
     b"var exp = 1e-5\n"
     b"\n"
     b"class Inner:\n"
     b"\tpass\n"
     b"\n"
     b"func _ready():\n"
     b"\tprint(\"hello\")\n"
     b"\tname = 'world'\n"
     b"\tvar long_text = \"\"\"triple double\"\"\"\n"
     b"\tvar raw = '''triple'''\n"
     b"\tvar bad = \"unclosed\n"
     b"\tscore += 1\n"
     b"\n"
     b"@onready var sprite = $Sprite/Body\n"
     b"%UniqueNode.visible = true\n"),

    ("gdscript", "all_styles",
     [GD_KW, GD_HIGHLIGHT_KW, "-", "-"],
     "-",
     b"# Enumerate all styles\n"
     b"# comment=1\n"
     b"\n"
     b"# whitespace=0\n"
     b"\t# w\n"
     b"\n"
     b"# number=2\n"
     b"37\n"
     b"\n"
     b"# double-quoted-string=3\n"
     b"\"str\"\n"
     b"\n"
     b"# single-quoted-string=4\n"
     b"'str'\n"
     b"\n"
     b"# keyword=5\n"
     b"pass\n"
     b"\n"
     b"# triple-quoted-string=6\n"
     b"'''str'''\n"
     b"\n"
     b"# triple-double-quoted-string=7\n"
     b"\"\"\"str\"\"\"\n"
     b"\n"
     b"# class-name=8\n"
     b"class ClassName:\n"
     b"\tpass\n"
     b"\n"
     b"# function-name=9\n"
     b"func function_name():\n"
     b"\tpass\n"
     b"\n"
     b"# operator=10\n"
     b"1 + 3\n"
     b"\n"
     b"# identifier=11\n"
     b"var identifier = 2\n"
     b"\n"
     b"# comment-block=12\n"
     b"## block\n"
     b"\n"
     b"# unclosed-string=13\n"
     b"\" unclosed\n"
     b"\n"
     b"# highlighted-identifier=14\n"
     b"var node = Node2D.new()\n"
     b"print(value)\n"
     b"\n"
     b"# annotation=15\n"
     b"@onready\n"
     b"var a = 3\n"
     b"@onready var b = 3\n"
     b"\n"
     b"# node-identifier=16\n"
     b"%node\n"
     b"$node\n"),

    ("gdscript", "options",
     [GD_KW, "open print sqrt", "-", "-"],
     "lexer.gdscript.literals.binary=0;"
     "lexer.gdscript.strings.over.newline=1;"
     "lexer.gdscript.keywords2.no.sub.identifiers=1",
     b"var bin = 0b1010\n"
     b"var oct = 0o712\n"
     b"var keep = 0x1F\n"
     b"\n"
     b"var joined = \"spans\n"
     b"newline still string\"\n"
     b"\n"
     b"foo.open\n"
     b"var open = 1\n"
     b"print(sqrt(4))\n"),

    ("gdscript", "folding",
     [GD_KW, "-", "-", "-"],
     "fold=1;fold.gdscript.quotes=1;fold.compact=1",
     b"class_name Player\n"
     b"extends Node2D\n"
     b"\n"
     b"var s = \"\"\"multi\n"
     b"line\n"
     b"string\"\"\"\n"
     b"\n"
     b"func _ready():\n"
     b"\tif true:\n"
     b"\t\tprint(\"x\")\n"
     b"\telse:\n"
     b"\t\tprint(\"y\")\n"
     b"\n"
     b"# comment\n"),

    # --- nim ---

    ("nim", "basic",
     [NIM_KW, "-", "-", "-"],
     "-",
     b"# Tests for Nim\n"
     b"let s = \"foobar\"\n"
     b"## doc line comment\n"
     b"proc main() =\n"
     b"  var x: int = 10\n"
     b"  var ch = 'c'\n"
     b"  var t = '''triple'''\n"
     b"  var bad = \"unclosed\n"
     b"  echo \"hi\"\n"
     b"  if x > 5:\n"
     b"    echo \"big\"\n"),
    ("nim", "numbers",
     [NIM_KW, "-", "-", "-"],
     "-",
     b"10_000\n"
     b"10__000\n"
     b"10_\n"
     b"1....5\n"
     b"1.ident\n"
     b"1._ident\n"
     b"0x1F'u8\n"
     b"0b1010\n"
     b"0o777\n"
     b"0c77\n"
     b"0b12\n"
     b"0o8\n"
     b"1.5\n"
     b"1.5e10\n"
     b"1.5E-3\n"
     b"0x1.8\n"
     b"0x1.g\n"
     b"1e10\n"
     b"100\n"),

    ("nim", "strings_and_comments",
     [NIM_KW, "-", "-", "-"],
     "-",
     b"# Tests for Nim\n"
     b"let s = \"foobar\"\n"
     b"\n"
     b"# Feature #1260\n"
     b"{.ident.}\n"
     b"stdin.readLine.split.map(parseInt).max.`$`.echo(\" is the maximum!\")\n"
     b"\n"
     b"# Feature #1261\n"
     b"proc `$` (x: myDataType): string = ...\n"
     b"if `==`( `+`(3,4),7): echo \"True\"\n"
     b"\n"
     b"# Feature #1262\n"
     b"let standardDoubleLitRawStr = R\"A raw string\\\"\n"
     b"let standardTripleLitRawStr = R\"\"\"A triple-double raw string\\\"\"\"\"\n"
     b"let customDoubleLitRawStr = customIdent\"A string\\\"\n"
     b"let customTripleLitRawStr = customIdent\"\"\"A triple-double raw string\\\"\"\"\"\n"
     b"\n"
     b"# Feature #1268\n"
     b"#[ nested #[ block\n"
     b"comment ]# still open\n"
     b"]##\n"
     b"\n"
     b"let s2 = \"\"\"triple \"with\" quotes->\"\"\"\"\"\n"
     b"##[ doc block\n"
     b"comment ]##\n"),

    ("nim", "folding",
     [NIM_KW, "-", "-", "-"],
     "fold=1",
     b"proc main() =\n"
     b"  var x = 1\n"
     b"  if x:\n"
     b"    echo \"yes\"\n"
     b"  else:\n"
     b"    echo \"no\"\n"
     b"\n"
     b"#[ block\n"
     b"comment ]#\n"
     b"\n"
     b"while true:\n"
     b"  echo \"loop\"\n"),

    # --- nimrod ---

    ("nimrod", "basic",
     [NIM_KW, "-", "-", "-"],
     "-",
     b"# comment\n"
     b"## doc comment\n"
     b"var x = 10\n"
     b"let s = \"string\"\n"
     b"let r = r\"raw\\string\"\n"
     b"let c = 'A'\n"
     b"let tri = \"\"\"triple\n"
     b"quoted\"\"\"\n"
     b"echo `plus`(1, 2)\n"
     b"if x == 10: echo true\n"),

    ("nimrod", "numbers_and_idents",
     [NIM_KW, "-", "-", "-"],
     "-",
     b"0b1010\n"
     b"0o777\n"
     b"0c21\n"
     b"0x1F\n"
     b"1_000_000\n"
     b"1.5e10\n"
     b"1.5E-3\n"
     b"1e10\n"
     b"1.\n"
     b"1.5.\n"
     b"10'i32\n"
     b"sm\xc3\xb6rg\xc3\xa5s not_in\n"
     b"is_not\n"
     b"echo true\n"),

    ("nimrod", "folding",
     [NIM_KW, "-", "-", "-"],
     "fold=1;fold.comment.nimrod=1;fold.quotes.nimrod=1",
     b"var triple = \"\"\"line1\n"
     b"line2\n"
     b"line3\"\"\"\n"
     b"\n"
     b"proc foo() =\n"
     b"  if true:\n"
     b"    echo 1\n"
     b"  else:\n"
     b"    echo 2\n"
     b"\n"
     b"# comment block\n"
     b"# continues here\n"
     b"\n"
     b"while true:\n"
     b"  echo \"loop\"\n"),

    # --- tads3 ---

    # Word-buffer boundary: the reference collects words into a
    # 250-byte stack buffer (s[250] in the string-scanning path);
    # these words exceed it, pinning the observable behaviour.
    ("tads3", "word_buffer_boundary",
     [TADS3_KW, TADS3_USER1, TADS3_USER2, TADS3_USER3],
     "-",
     b"    " + b"obj" + b"t" * 300 + b" = 1\n"
     b"    " + b"s" * 260 + b": object\n"
     b"    t = '" + b"u" * 280 + b"'\n"),

    ("tads3", "basic",
     [TADS3_KW, TADS3_USER1, TADS3_USER2, TADS3_USER3],
     "-",
     b"# TADS3 test\n"
     b"#charset \"us-ascii\"\n"
     b"\n"
     b"// line comment\n"
     b"/* block\n"
     b"   comment */\n"
     b"\n"
     b"silverKey : Key 'small silver key'\n"
     b"        \"A small key glints in the sunlight. \"\n"
     b";\n"
     b"\n"
     b"local i = 0x1F + 42;\n"
     b"local f = 1.5e-10;\n"
     b"local g = .75;\n"
     b"\n"
     b"if (i is in myList) {\n"
     b"        i = nil;\n"
     b"}\n"
     b"x not in otherList;\n"
     b"y = a is b;\n"
     b"\n"
     b"thing dobj iobj silverKey brassLamp\n"
     b"item room actor\n"
     b"myIdentifier ... ;\n"),

    ("tads3", "strings",
     [TADS3_KW, TADS3_USER1, TADS3_USER2, TADS3_USER3],
     "-",
     b"\"A {The doctor's/his} coat hangs here. \"\n"
     b"'The <.p> message parameter'\n"
     b"'Plain <b>bold</b> text'\n"
     b"'A tag with an attribute <a href=\"link\">click</a>'\n"
     b"\"Another <font size='3'>tag</font> here. \"\n"
     b"'An escaped \\' quote and a \\\\ backslash.'\n"
     b"\"Also \\\" escaped and \\\\ too. \"\n"
     b"'a < b comparison'\n"
     b"\"A <./n> directive and <.code> blocks\"\n"),

    ("tads3", "interpolation",
     [TADS3_KW, TADS3_USER1, TADS3_USER2, TADS3_USER3],
     "-",
     b"\"The value is << x >>. Done. \"\n"
     b"\"Test << rug.moved ? ' and a hole in the floor. ' : nil >>.\"\n"
     b"\"Nested << one + << two >> >> here. \"\n"
     b"'Single quoted strings do not interpolate << x >>'\n"
     b"\"Outer << a ? \"plain\" : 'q' >> tail. \"\n"
     b"'<font size=\"<< size >>\">big</font>'\n"
     b"\"An <em>emphasis << count >> times</em> done. \"\n"),

    ("tads3", "folding",
     [TADS3_KW, TADS3_USER1, TADS3_USER2, TADS3_USER3],
     "fold=1",
     b"silverKey : Key 'small silver key' 'small silver key'\n"
     b"        \"A small key glints in the sunlight. \"\n"
     b";\n"
     b"\n"
     b"box : Container {\n"
     b"        'cardboard box'\n"
     b"        \"It is a box. \"\n"
     b"        lid : Lid {\n"
     b"                'the lid'\n"
     b"                \"Covers the box. \"\n"
     b"        }\n"
     b"}\n"
     b"\n"
     b"/* A comment\n"
     b"   spanning lines. */\n"
     b"\n"
     b"room : Room 'Start Room'\n"
     b"        \"You are standing in a room. \"\n"
     b";\n"
     b"\n"
     b"after : object\n"
     b"    value = 42\n"
     b";\n"),

    # --- troff ---

    ("troff", "basic",
     [TROFF_REQUESTS, TROFF_FLOW_COND, TROFF_FLOW_NOCOND, TROFF_IGNORE_BLOCKS,
      TROFF_ENDMAC_BLOCKS],
     "-",
     b".\\\" comment line\n"
     b".TH TROFF 1 \"2024\"\n"
     b".SH NAME\n"
     b"troff \\- format documents\n"
     b".nf\n"
     b".sp 1\n"
     b".ll 3.5c\n"
     b".ps +3\n"
     b"Text with \\fBbold\\fP and \\fIitalic\\fP fonts.\n"
     b"Strings: \\*mystr \\*(my \\*[long name] and macros \\$1 \\$(xy)\n"
     b"Numbers: \\n(xx \\n+3 \\n-1 \\na and registers \\R'units .95i'\n"
     b"Env: \\V[user] and \\v'0.5m' \\h'1m'\n"
     b".nr myreg 12\n"
     b".MYMACRO \"quoted text\" more\n"
     b".rr myreg\n"),

    ("troff", "escapes",
     [TROFF_REQUESTS, TROFF_FLOW_COND, TROFF_FLOW_NOCOND, TROFF_IGNORE_BLOCKS,
      TROFF_ENDMAC_BLOCKS],
     "-",
     b"Escapes: \\*s \\*(xy \\*[long name] \\$1 \\$(xy) \\V[env] \\n(xx \\n+1 \\n-1 \\R'units'\n"
     b"Fonts: \\fR \\f(BI \\f[C] and colours \\m[red] \\M[bg]\n"
     b"Sizes: \\s12 \\s+3 \\s-2 \\s'40' \\s(+12 and \\sz\n"
     b"Glyphs: \\a \\e \\(bs \\[aa] \\C'xx' \\N'45'\n"
     b"Draw: \\D'l 1i 2i' \\v'0.5m' \\h'1m' \\L'3i' and overstrike \\o'abc'\n"
     b"Misc: \\H'44' \\S'20' \\w'wide' \\x'0.5m' \\X'ps: x' \\Y[macro] \\Z'still' \\b'xyz'\n"
     b"Tests: \\A'name' \\B'expr' and suppressions \\O0 \\O2\n"
     b"Blocks: \\{ nested \\} inline\n"
     b"Transparent: \\?embedded text\\? continues\n"
     b"Comment midline \\\" rest is comment\n"
     b"Final line \\# swallow comment\n"),

    ("troff", "flow_control",
     [TROFF_REQUESTS, TROFF_FLOW_COND, TROFF_FLOW_NOCOND, TROFF_IGNORE_BLOCKS,
      TROFF_ENDMAC_BLOCKS],
     "fold=1",
     b".if 'foo'bar' .tm \"strings matched\"\n"
     b".if !'a'b' .tm nope\n"
     b".if (n >= 3) .tm \"big\"\n"
     b".nr i 0\n"
     b".while (i < 3) \\{\\\n"
     b".nr i +1\\\n"
     b".\\}\n"
     b".ie 'x'y' .tm yes\n"
     b".el .tm \"no\"\n"
     b".nop\n"
     b"\\{.tm inside brace\\}\n"),

    ("troff", "ignore_and_endmac",
     [TROFF_REQUESTS, TROFF_FLOW_COND, TROFF_FLOW_NOCOND, TROFF_IGNORE_BLOCKS,
      TROFF_ENDMAC_BLOCKS],
     "fold=1",
     b".\\\" troff fold test\n"
     b".de MYMAC\n"
     b"Body of the macro.\n"
     b"..\n"
     b"Not in a block.\n"
     b".ig\n"
     b"Ignored text\n"
     b"another line\n"
     b"..\n"
     b"After ignore.\n"
     b".ig END\n"
     b"more ignored\n"
     b".END\n"
     b".de OTHER TAIL\n"
     b"other body\n"
     b".TAIL\n"
     b".\n"
     b"Text after a lone dot.\n"),

    # ------------------------------------------------------------------
    # AutoIt3 (au3)
    # ------------------------------------------------------------------
    ("au3", "basic",
     [AU3_KW, AU3_FUNC, AU3_MACRO, AU3_SENTKEYS, AU3_PP, AU3_SPECIAL,
      AU3_EXPAND, AU3_UDF],
     "-",
     b"; line comment\n"
     b"#include <FileConstants.au3>\n"
     b"#comments-start\n"
     b"block comment line\n"
     b"#comments-end\n"
     b"Global $gVar = 10\n"
     b"Local $result = Abs($gVar) + 0x1F\n"
     b"If @error Or $gVar = 2.5e3 Then\n"
     b'    MsgBox(0, "Title", "text with ""inner"" quotes")\n'
     b"EndIf\n"
     b'Send("{enter 2}")\n'
     b"Local $b = True And Not False\n"
     b"ConsoleWrite(_ArrayAdd($a, 1) & @CRLF)\n"
     b"$obj.Item.Value = 5\n"),
    ("au3", "sendkeys_and_continuation",
     [AU3_KW, AU3_FUNC, AU3_MACRO, AU3_SENTKEYS, AU3_PP, AU3_SPECIAL,
      AU3_EXPAND, AU3_UDF],
     "-",
     b'Send("{TAB}{DOWN 3}{UP}{f5}")\n'
     b"Local $x = 1 + _\n"
     b"    2 + _\n"
     b"    3\n"
     b'Send("raw { brace")\n'
     b"Switch $x\n"
     b"Case 1\n"
     b"    ContinueCase\n"
     b"Case 2\n"
     b"    ExitLoop\n"
     b"EndSwitch\n"
     b"Select\n"
     b"Case $x = 1\n"
     b"    $x += 1\n"
     b"EndSelect\n"),

    # Word-buffer boundary: the reference collects send keys and their
    # repeat specifications into 100-byte stack buffers
    # (szKey[100]/szSpecial[100], LexAU3.cxx); these keys and specs
    # exceed them, pinning the observable behaviour.
    ("au3", "sendkey_boundary",
     [AU3_KW, AU3_FUNC, AU3_MACRO, AU3_SENTKEYS, AU3_PP, AU3_SPECIAL,
      AU3_EXPAND, AU3_UDF],
     "-",
     b'Send("{' + b"K" * 120 + b' 3")\n'
     b'Send("{ENTER ' + b"9" * 120 + b'}")\n'
     b'Send("{' + b"Q" * 99 + b' ' + b"7" * 99 + b'}")\n'),

    ("au3", "folding",
     [AU3_KW, AU3_FUNC, AU3_MACRO, AU3_SENTKEYS, AU3_PP, AU3_SPECIAL,
      AU3_EXPAND, AU3_UDF],
     "fold=1;fold.compact=1",
     b"#region main\n"
     b"Func Test($a)\n"
     b"    If $a Then\n"
     b"        $a = 0\n"
     b"    Else\n"
     b"        $a = 1\n"
     b"    EndIf\n"
     b"EndFunc\n"
     b"#endregion main\n"
     b"; comment run one\n"
     b"; comment run two\n"),

    # ------------------------------------------------------------------
    # Baan 3GL/4GL (baan)
    # ------------------------------------------------------------------
    ("baan", "basic",
     [BAAN_KW, BAAN_STD, BAAN_ABRIDGED, BAAN_MAIN_SEC, BAAN_SUB_SEC,
      BAAN_PREDEF, BAAN_ATTR, BAAN_ENUMS],
     "-",
     b"| line comment\n"
     b"|* documentation comment\n"
     b"long i\n"
     b"string name(20)\n"
     b"i = 10\n"
     b"i = -0x1F\n"
     b"i = 2.5e3\n"
     b"if i > 5 then\n"
     b'    name = "quoted string"\n'
     b"endif\n"
     b"select tccom001.*\n"
     b"from tccom001\n"
     b"where tccom001._index1 = {:name}\n"
     b"selectdo\n"
     b"    name = tccom001.nama\n"
     b"endselect\n"
     b'seq.open("file", "r")\n'
     b"e = chart.add(1)\n"),
    ("baan", "sections_and_preprocessor",
     [BAAN_KW, BAAN_STD, BAAN_ABRIDGED, BAAN_MAIN_SEC, BAAN_SUB_SEC,
      BAAN_PREDEF, BAAN_ATTR, BAAN_ENUMS],
     "-",
     b"before.program:\n"
     b"    long i\n"
     b"functions:\n"
     b"function long test()\n"
     b"    return 0\n"
     b"end\n"
     b"form.1:\n"
     b"init.form:\n"
     b"    on.input:\n"
     b"#pragma asm\n"
     b"#include 1 \n"
     b"#unknown directive\n"
     b"#context_off\n"
     b"dllusage\n"
     b"docs line\n"
     b"enddllusage\n"),
    ("baan", "folding",
     [BAAN_KW, BAAN_STD, BAAN_ABRIDGED, BAAN_MAIN_SEC, BAAN_SUB_SEC,
      BAAN_PREDEF, BAAN_ATTR, BAAN_ENUMS],
     "fold=1;fold.comment=1",
     b"before.program:\n"
     b"    if true then\n"
     b"        long i\n"
     b"    endif\n"
     b"functions:\n"
     b"function test()\n"
     b"    for i = 1 to 10\n"
     b"        | body\n"
     b"    endfor\n"
     b"end\n"
     b"| comment run\n"
     b"| continues\n"),

    # ------------------------------------------------------------------
    # Haskell (haskell / literatehaskell)
    # ------------------------------------------------------------------
    ("haskell", "basic",
     [HASKELL_KW, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "-",
     b"module Main where\n"
     b"\n"
     b"import Data.List (sort, group)\n"
     b"import qualified Data.Map as M hiding (empty)\n"
     b"import safe Foreign.C.String\n"
     b"\n"
     b"foreign import ccall safe \"header.h\" c_func :: Int -> Int\n"
     b"\n"
     b"data Shape = Circle Double | Rect Double Double\n"
     b"  deriving (Show, Eq)\n"
     b"\n"
     b"type family F a\n"
     b"type instance F Int = Double\n"
     b"\n"
     b"main :: IO ()\n"
     b"main = do\n"
     b"  let xs = [1, 2.5, 0x1F, 0o17, 1.0e-3, 42##]\n"
     b"      cons = Data.List.sort . group $ xs\n"
     b"  if cons == M.empty then return () else print cons\n"
     b"  flag = True && False\n"
     b"  ch = 'a'\n"
     b"  {-# INLINE main #-}\n"
     b"  where\n"
     b"    helper x = x + 1\n"),
    ("haskell", "comments_and_quirks",
     [HASKELL_KW_MIN, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "-",
     b"-- a line comment\n"
     b"--> operator not a comment\n"
     b"{- outer\n"
     b"  {- nested\n"
     b"     {- deeper -}\n"
     b"  still nested -}\n"
     b"done -}\n"
     b"{-# LANGUAGE BangPatterns\n"
     b"   , LambdaCase #-}\n"
     b"ok = 1\n"
     b"#if defined(mingw32_HOST_OS)\n"
     b"#define PIC \\\n"
     b"  1\n"
     b"#endif\n"
     b"import qualified Data.Map as M hiding (empty)\n"
     b"quoted = 'foo\n"
     b"promoted = ''Bar\n"
     b"consop = '(:~>)\n"
     b"promlist = '[Int]\n"
     b"ch = 'a'\n"
     b"bad = \"unterminated\n"
     b"lambda = \\x -> x\n"
     b"cont = \"line \\\n"
     b"     \\continued\"\n"
     b"{-# OPTIONS_GHC -Wall\n"
     b"#-}\n"),
    ("haskell", "folding",
     [HASKELL_KW, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "fold=1;fold.compact=1;fold.haskell.imports=1",
     b"module Main where\n"
     b"\n"
     b"import Data.List\n"
     b"import Data.Map\n"
     b"\n"
     b"main = do\n"
     b"    let xs = [1..10]\n"
     b"    if null xs\n"
     b"        then return ()\n"
     b"        else do\n"
     b"            print xs\n"
     b"            print xs\n"
     b"    where\n"
     b"        helper = sort\n"
     b"\n"
     b"-- trailing comment\n"),
    ("literatehaskell", "basic",
     [HASKELL_KW, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "-",
     b"Literate text in bird style.\n"
     b"Blank lines stay comments too.\n"
     b"\n"
     b"> module Main where\n"
     b"> main = do\n"
     b">     putStrLn \"hello\"\n"
     b"\n"
     b"Prose with a > not at column zero.\n"
     b"\n"
     b"> x :: Int\n"
     b"> x = 42\n"
     b"\n"
     b"The end.\n"),
    ("literatehaskell", "latex",
     [HASKELL_KW, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "-",
     b"LaTeX-style literate Haskell.\n"
     b"\\begin{code}\n"
     b"module Main where\n"
     b"main = print 42\n"
     b"\\end{code}\n"
     b"Back to prose after the block.\n"
     b"\n"
     b"  \\begin{code}  \n"
     b"indented = 1\n"
     b"\\end{code}\n"
     b"A false delimiter with trailing junk:\n"
     b"\\begin{code} junk\n"
     b"still just a comment\n"
     b"\\end{code}\n"),
    ("literatehaskell", "folding",
     [HASKELL_KW, HASKELL_FFI, HASKELL_RESERVED_OPS],
     "fold=1;fold.compact=1",
     b"Prose before any code.\n"
     b"\n"
     b"> module Main where\n"
     b"> main = do\n"
     b">     if True\n"
     b">         then print 1\n"
     b">         else print 2\n"
     b"\n"
     b"Prose between blocks.\n"
     b"\n"
     b"> helper :: Int -> Int\n"
     b"> helper x = x + 1\n"),

    # ------------------------------------------------------------------
    # Julia (julia)
    # ------------------------------------------------------------------
    ("julia", "basic",
     [JULIA_KW, JULIA_TYPES, JULIA_CONSTANTS, JULIA_FUNCS],
     "-",
     b"# a comment\n"
     b"const bar = '\\n'\n"
     b"x = 1\n"
     b"y = 0x1f\n"
     b"z = 0b1010\n"
     b"w = 0o777\n"
     b"n = 1.0e10\n"
     b"m = 3.14\n"
     b"d = .5\n"
     b"sep = 1_000_000\n"
     b"s = \"string\"\n"
     b"t = \"with \\\"escape\\\" and \\\\$dollar\"\n"
     b"function test_fun(a::Int, b::T) where T <: Number\n"
     b"    println(a)\n"
     b"    println(\"foo $(bar)\")\n"
     b"end\n"
     b"r = a[begin:end]\n"
     b"for i in 1:10\n"
     b"    println(i)\n"
     b"end\n"),

    ("julia", "interpolation",
     [JULIA_KW, JULIA_TYPES, JULIA_CONSTANTS, JULIA_FUNCS],
     "-",
     b"name = \"world\"\n"
     b"s1 = \"hello $name\"\n"
     b"s2 = \"nested $(name * \"!\")\"\n"
     b"s3 = \"multi $(a + (b - c)) end\"\n"
     b"s4 = \"two $x and $y\"\n"
     b"raw1 = raw\"no $interp\"\n"
     b"cmd = `echo $name`\n"
     b"cmd2 = `echo 1`\n"
     b"cmdraw = raw`echo $PROFILE`\n"
     b"#= a block\n"
     b"comment =#\n"
     b"#= outer #= inner =# still comment =#\n"
     b"lit = \"\"\"\n"
     b"docstring text\n"
     b"\"\"\"\n"
     b"m = @mymacro\n"
     b"sym = :asymbol\n"
     b"push!(arr, s1 :s2)\n"),

    ("julia", "unicode_operators",
     [JULIA_KW, JULIA_TYPES, JULIA_CONSTANTS, JULIA_FUNCS],
     "-",
     # UTF-8 encoded: √ U+221A, ∀ U+2200, ∃ U+2203, ∄ U+2204,
     # α U+03B1, β U+03B2, ≤ U+2264, ² U+00B2, ′ U+2032, ″ U+2033.
     b"res = [\xe2\x88\x9ai for i in 1:10]\n"
     b"\xe2\x88\x80=1; \xe2\x88\x83=2; \xe2\x88\x84=3;\n"
     b"\xce\xb1=1 \xce\xb2=2\n"
     b"a \xe2\x89\xa4 b\n"
     b"test_fun\xc2\xb2(:sym, true, raw\"test\", `echo 1`)\n"
     b"x\xe2\x80\xb2 + x\xe2\x80\xb3\n"
     b"a\xc2\xb2 + b\xc2\xb2 = c\xc2\xb2\n"
     b"f\xe2\x80\xb2\xe2\x80\xb3(1)\n"),

    ("julia", "options",
     [JULIA_KW, JULIA_TYPES, JULIA_CONSTANTS, JULIA_FUNCS],
     "lexer.julia.highlight.lexerror=1;lexer.julia.highlight.typeannotation=1",
     b"function f(a::Int, b::T) where T <: Number\n"
     b"    return a\n"
     b"end\n"
     b"c1 = 'a'\n"
     b"c2 = '\\n'\n"
     b"c3 = '\\x41'\n"
     b"c4 = '\\u2200'\n"
     b"c5 = 'yy'\n"
     b"c6 = '\\q'\n"
     b"c7 = '''\n"
     b"bad = 0x1g2\n"
     b"fine = 1.0e10\n"
     b"v::Int = 3\n"
     b"x::Number = 4\n"),

    ("julia", "folding",
     [JULIA_KW, JULIA_TYPES, JULIA_CONSTANTS, JULIA_FUNCS],
     "fold=1",
     b"\"\"\"\n"
     b"docstring\n"
     b"\"\"\"\n"
     b"function f(x)\n"
     b"    #= block\n"
     b"    comment =#\n"
     b"    if x\n"
     b"        return 1\n"
     b"    end\n"
     b"end\n"
     b"for i in 1:10\n"
     b"    println(i)\n"
     b"end\n"
     b"module M\n"
     b"struct S\n"
     b"    x\n"
     b"end\n"
     b"end\n"
     b"let y = 1\n"
     b"    while y < 3\n"
     b"        y += 1\n"
     b"    end\n"
     b"end\n"),

    # ------------------------------------------------------------------
    # Raku (raku)
    # ------------------------------------------------------------------
    ("raku", "basic",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "-",
     b"use v6.c;\n"
     b"\n"
     b"# Normal single line comment\n"
     b"my Int $i = 0;\n"
     b"my Rat $r = 3.142;\n"
     b"my Str $backslash = \"\\\\\";\n"
     b"my Str $s = \"Hello, world! \\$i == $i and \\$r == $r\";\n"
     b"say $s;\n"
     b"my @array = (1, 2, 3);\n"
     b"my %hash = ( AAA => 1, BBB => 2 );\n"
     b"my $x = 0x1F;\n"
     b"my $y = 0b1010;\n"
     b"my $z = 0o755;\n"
     b"my $e = 1.5e3;\n"
     b"my $v = 1.2.3;\n"
     b"my $r2 = 1..10;\n"
     b"say 'single quoted';\n"
     b"sub function {\n"
     b"\treturn 42;\n"
     b"}\n"
     b"my $func = &function;\n"
     b"say $func();\n"
     b"class Calculations {\n"
     b"\tmethod TOP($/) { }\n"
     b"}\n"),

    # Word-buffer boundary: the reference collects words into
    # 100-byte buffers (s[100]) but skips by the true word length, so
    # truncation cannot reach the styling (the audit's evidence).
    ("raku", "word_buffer_boundary",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "-",
     b"my " + b"\x24" + b"l" * 150 + b" = 1;\n"
     b"my " + b"w" * 120 + b" = 2;\n"
     b"my short = 3;\n"),

    ("raku", "quoting",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "-",
     b"my $a = q[This back\\slash stays];\n"
     b"my $b = q[This back\\\\slash stays];\n"
     b"my $c = Q:q!Just a literal \"\\n\" here!;\n"
     b"my $d = qw/a b c/;\n"
     b"my $e = <f fo foo food>;\n"
     b"my $rx = rx/^\\d+ $/;\n"
     b"if \"abc\" ~~ m:g/ b / { say \"found\" }\n"
     b"my $s2 = s/a/b/;\n"
     b"my $t = tr/a..y/A..Y/;\n"
     b"regex R { \\d+ }\n"
     b"token TOP { <R> }\n"
     b"rule calc { <num>+ }\n"
     b"say qq:to/END/;\n"
     b"A multi-line\n"
     b"string with interpolated vars: $i, $r\n"
     b"END\n"
     b"sub function {\n"
     b"\treturn q:to/EOD/;\n"
     b"Here is\n"
     b"some multi-line\n"
     b"string\n"
     b"EOD\n"
     b"}\n"),

    ("raku", "pod_and_comments",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "-",
     b"=begin pod\n"
     b"POD Documentation...\n"
     b"=end pod\n"
     b"\n"
     b"#`{{\n"
     b"*** This is a multi-line comment ***\n"
     b"}}\n"
     b"\n"
     b"my @array = #`[[ inline comment ]] <f fo foo food>;\n"
     b"my $var = 42;\n"
     b"#`{ single bracket }\n"
     b"say 1; #`{ trailing }\n"),

    ("raku", "grammar",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "-",
     b"grammar Calculator {\n"
     b"\ttoken TOP { <calc-op> }\n"
     b"\tproto rule calc-op {*}\n"
     b"\t\t  rule calc-op:sym<add> { <num> '+' <num> }\n"
     b"\t\t  rule calc-op:sym<sub> { <num> '-' <num> }\n"
     b"    token num { \\d+ }\n"
     b"}\n"
     b"\n"
     b"class Calculations {\n"
     b"\tmethod TOP ($/) { make $<calc-op>.made; }\n"
     b"\tmethod calc-op:sym<add> ($/) { make [+] $<num>; }\n"
     b"}\n"
     b"\n"
     b"say Calculator.parse('2 + 3', actions => Calculations).made;\n"),

    ("raku", "folding",
     [RAKU_KW, RAKU_FUNCTIONS, RAKU_TYPES_BASIC, RAKU_TYPES_COMPOSITE,
      RAKU_TYPES_DOMAIN, RAKU_TYPES_EXCEPTIONS, RAKU_ADVERBS],
     "fold=1",
     b"# comment run\n"
     b"# comment run\n"
     b"#`\n"
     b"embedded multi\n"
     b")\n"
     b"=begin pod\n"
     b"POD Documentation...\n"
     b"=end pod\n"
     b"grammar Calculator {\n"
     b"\ttoken TOP { <calc-op> }\n"
     b"\tproto rule calc-op {*}\n"
     b"}\n"
     b"class Calculations {\n"
     b"\tmethod TOP ($/) { }\n"
     b"\tmethod other {\n"
     b"\t\tif True {\n"
     b"\t\t\tsay 1;\n"
     b"\t\t}\n"
     b"\t}\n"
     b"}\n"
     b"sub f {\n"
     b"\treturn 1;\n"
     b"}\n"),
]




def main():
    if len(sys.argv) != 4:
        print(__doc__)
        return 1
    lexilla_dir, scintilla_include, repo_root = sys.argv[1], sys.argv[2], sys.argv[3]
    out_dir = os.path.join(repo_root, "crates", "syntax", "tests", "fixtures")
    os.makedirs(out_dir, exist_ok=True)

    # Build the reference harness next to the reference sources.
    # The harness is kept in tools/reference_dump.cpp; LEXILLA_REFERENCE_DUMP
    # overrides the location (for example when using an unmodified checkout).
    candidates = [
        os.environ.get("LEXILLA_REFERENCE_DUMP", ""),
        os.path.join(repo_root, "tools", "reference_dump.cpp"),
        os.path.join(repo_root, "..", "..", "scripts", "reference_dump.cpp"),
        os.path.join(os.path.dirname(repo_root), "reference_dump.cpp"),
    ]
    script = next((c for c in candidates if c and os.path.exists(c)), None)
    if script is None:
        print("reference_dump.cpp not found; set LEXILLA_REFERENCE_DUMP to its path.")
        return 4
    binary = tempfile.mktemp(prefix="reference_dump_")
    # Compile every reference lexer together with the catalogue in
    # src/Lexilla.cxx so any ported lexer can get fixtures without editing
    # the generator.
    lexers_dir = os.path.join(lexilla_dir, "lexers")
    lexer_sources = sorted(
        name for name in os.listdir(lexers_dir)
        if name.startswith("Lex") and name.endswith(".cxx"))
    if not lexer_sources:
        print("no lexer sources found in", lexers_dir)
        return 5
    build = subprocess.run(
        ["g++", "-std=c++20", "-D_CRT_SECURE_NO_WARNINGS=1",
         "-I", os.path.join(lexilla_dir, "include"),
         "-I", os.path.join(lexilla_dir, "lexlib"),
         "-I", scintilla_include,
         "-I", os.path.join(lexilla_dir, "test"),
         script,
         *[os.path.join(lexers_dir, name) for name in lexer_sources],
         os.path.join(lexilla_dir, "src", "Lexilla.cxx"),
         os.path.join(lexilla_dir, "test", "TestDocument.cxx"),
         os.path.join(lexilla_dir, "lexlib", "Accessor.cxx"),
         os.path.join(lexilla_dir, "lexlib", "CharacterCategory.cxx"),
         os.path.join(lexilla_dir, "lexlib", "CharacterSet.cxx"),
         os.path.join(lexilla_dir, "lexlib", "DefaultLexer.cxx"),
         os.path.join(lexilla_dir, "lexlib", "InList.cxx"),
         os.path.join(lexilla_dir, "lexlib", "LexAccessor.cxx"),
         os.path.join(lexilla_dir, "lexlib", "LexerBase.cxx"),
         os.path.join(lexilla_dir, "lexlib", "LexerModule.cxx"),
         os.path.join(lexilla_dir, "lexlib", "LexerSimple.cxx"),
         os.path.join(lexilla_dir, "lexlib", "OptionSet.cxx"),
         os.path.join(lexilla_dir, "lexlib", "PropSetSimple.cxx"),
         os.path.join(lexilla_dir, "lexlib", "StyleContext.cxx"),
         os.path.join(lexilla_dir, "lexlib", "WordList.cxx"),
         "-o", binary],
        capture_output=True, text=True)
    if build.returncode != 0:
        print(build.stderr)
        return 2

    manifest = []
    for lexer, name, keywords, props, text in FIXTURES:
        file_tag = lexer.replace("/", "-")
        text_path = os.path.join(out_dir, f"{file_tag}_{name}.txt")
        with open(text_path, "wb") as f:
            f.write(text)
        args = [binary, lexer] + list(keywords[:8])
        while len(args) < 10:
            args.append("-")
        args.append(props if props != "-" else "-")
        args.append(text_path)
        run = subprocess.run(args, capture_output=True, text=True)
        if run.returncode != 0:
            print(f"reference run failed for {name}: {run.stderr}")
            return 3
        expected_path = os.path.join(out_dir, f"{file_tag}_{name}.expected")
        with open(expected_path, "w") as f:
            f.write(run.stdout)
        manifest.append({
            "lexer": lexer,
            "name": name,
            "keywords": keywords,
            "props": props,
            "text_file": f"{file_tag}_{name}.txt",
            "expected_file": f"{file_tag}_{name}.expected",
        })
        print(f"generated {lexer}/{name} ({len(run.stdout)} bytes expected)")

    import json
    with open(os.path.join(out_dir, "manifest.json"), "w") as f:
        json.dump(manifest, f, indent=1)
    os.remove(binary)
    print(f"\n{len(manifest)} fixtures written to {out_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
