$NetBSD$

--- src/detection/terminalshell/terminalshell.c.orig	2026-11-28 05:22:51.000000000 +0000
+++ src/detection/terminalshell/terminalshell.c
@@ -400,11 +400,27 @@ static bool getShellVersionWinPowerShell
 }
 #endif
 
-bool fftsGetShellVersion(FFstrbuf* exe, const char* exeName, FFstrbuf* version) {
-    if (ffStrEqualsIgnCase(exeName, "sh")) { // #849
+#ifdef __NetBSD__
+static bool getShellVersionNetBSDSh(FFstrbuf* exe, FFstrbuf* version) {
+    // NETBSD_SHELL is read-only and cannot be exported, so read it through the shell itself.
+    if (ffProcessAppendStdOut(version, (char* const[]) { exe->chars, "-c", "printf '%s' \"$NETBSD_SHELL\"", nullptr }) != nullptr) {
         return false;
     }
 
+    // NetBSD sh version format: YYYYMMDD BUILD:[...] REJECT_NULS
+    ffStrbufSubstrBeforeFirstC(version, ' ');
+    return version->length > 0;
+}
+#endif
+
+bool fftsGetShellVersion(FFstrbuf* exe, const char* exeName, FFstrbuf* version) {
+    if (ffStrEqualsIgnCase(exeName, "sh")) {
+#ifdef __NetBSD__
+        return getShellVersionNetBSDSh(exe, version);
+#else
+        return false; // #849
+#endif
+    }
     if (ffStrEqualsIgnCase(exeName, "bash")) {
         return getShellVersionBash(exe, version);
     }
