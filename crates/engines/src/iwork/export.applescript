on run argv
	set source to POSIX file (item 1 of argv)
	set target to POSIX file (item 2 of argv)
	with timeout of 600 seconds
		tell application id "com.apple.iWork.Pages"
			set opened to open source
			try
				save opened in target
			on error message number code
				close opened saving no
				error message number code
			end try
			close opened saving no
		end tell
	end timeout
end run
