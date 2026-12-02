# https://gist.github.com/sivachandran/3a0de157dccef822a230
include(CMakeParseArguments)

# Script to wrap opencl text with raw string delimiters and declare static char pointer. 
# Parameters
#   SOURCE_FILE     - The path of source file whose contents will be embedded in the header file.
#   VARIABLE_NAME   - The name of the variable for the string constant.
#   HEADER_FILE     - The path of header file.

set(oneValueArgs SOURCE_FILE VARIABLE_NAME HEADER_FILE)

# reads source file contents as hex string
file(READ ${TXT2STR_SOURCE_FILE} asciiString)

# Nember: MSVC limits one string literal to about 16 KB (error C2026), and the
# kernel is larger. Write it as several adjacent raw string literals, which
# the compiler joins into one string with exactly the same contents.
set(chunkSize 8000)
string(LENGTH "${asciiString}" textLength)
set(body "")
set(offset 0)
while(offset LESS textLength)
    string(SUBSTRING "${asciiString}" ${offset} ${chunkSize} chunk)
    string(APPEND body "R\"delim(${chunk})delim\"\n")
    math(EXPR offset "${offset} + ${chunkSize}")
endwhile()

# write the wrapped string declaration
file(WRITE ${TXT2STR_HEADER_FILE}
"static const char* ${TXT2STR_VARIABLE_NAME} =\nR\"delim(\n\n)delim\"\n${body}R\"delim(\n\n)delim\";\n")
