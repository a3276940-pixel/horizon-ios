#import <Security/Security.h>
#import "BaseAuthenticator.h"
#import "../LauncherPreferences.h"
#import "../ios_uikit_bridge.h"
#import "../utils.h"

@implementation BaseAuthenticator

static BaseAuthenticator *current = nil;

+ (id)current {
    // Look for the selected account once per selection, not on every access.
    static NSString *triedName;
    NSString *name = getPrefObject(@"internal.selected_account");
    if (current == nil && ![name isEqual:triedName]) {
        triedName = name;
        [self loadSavedName:name];
    }
    return current;
}

+ (void)setCurrent:(BaseAuthenticator *)auth {
    current = auth;
}

+ (NSString *)savedPathForName:(NSString *)name {
    if (name.length == 0) {
        return nil;
    }
    NSString *dir = [NSString stringWithFormat:@"%s/accounts", getenv("AME_HOME")];
    NSString *path = [dir stringByAppendingPathComponent:[name stringByAppendingPathExtension:@"json"]];
    if ([NSFileManager.defaultManager fileExistsAtPath:path]) {
        return path;
    }
    for (NSString *file in [NSFileManager.defaultManager contentsOfDirectoryAtPath:dir error:nil]) {
        if (![file.pathExtension isEqualToString:@"json"]) {
            continue;
        }
        NSString *candidate = [dir stringByAppendingPathComponent:file];
        NSDictionary *data = parseJSONFromFile(candidate);
        if (data[@"NSErrorObject"] == nil &&
            ([data[@"username"] isEqual:name] || [[data[@"xuid"] description] isEqual:name])) {
            return candidate;
        }
    }
    return nil;
}

+ (id)loadSavedName:(NSString *)name {
    NSString *path = [self savedPathForName:name];
    if (path == nil) {
        return nil;
    }
    NSMutableDictionary *authData = parseJSONFromFile(path);
    if (authData[@"NSErrorObject"] != nil) {
        NSError *error = ((NSError *)authData[@"NSErrorObject"]);
        if (error.code != NSFileReadNoSuchFileError) {
            showDialog(localize(@"Error", nil), error.localizedDescription);
        }
        return nil;
    }

    BaseAuthenticator *auth;
    if ([authData[@"expiresAt"] longValue] == 0) {
        auth = [[LocalAuthenticator alloc] initWithData:authData];
    } else { 
        auth = [[MicrosoftAuthenticator alloc] initWithData:authData];
    }
    auth.savedPath = path;
    return auth;
}

- (id)initWithData:(NSMutableDictionary *)data {
    current = self = [self init];
    self.authData = data;
    return self;
}

- (id)initWithInput:(NSString *)string {
    NSMutableDictionary *data = [[NSMutableDictionary alloc] init];
    data[@"input"] = string;
    return [self initWithData:data];
}

- (void)loginWithCallback:(Callback)callback {
}

- (void)refreshTokenWithCallback:(Callback)callback {
}

- (BOOL)saveChanges {
    NSError *error;

    [self.authData removeObjectForKey:@"input"];

    NSString *newPath = [NSString stringWithFormat:@"%s/accounts/%@.json", getenv("AME_HOME"), self.authData[@"username"]];
    if (self.savedPath != nil && ![self.savedPath isEqualToString:newPath]) {
        // Loaded from a file named otherwise (by xuid): keep that file, no duplicate.
        newPath = self.savedPath;
    } else if (self.authData[@"oldusername"] != nil && ![self.authData[@"username"] isEqualToString:self.authData[@"oldusername"]]) {
        NSString *oldPath = [NSString stringWithFormat:@"%s/accounts/%@.json", getenv("AME_HOME"), self.authData[@"oldusername"]];
        [NSFileManager.defaultManager moveItemAtPath:oldPath toPath:newPath error:&error];
        // handle error?
    }

    [self.authData removeObjectForKey:@"oldusername"];

    error = saveJSONToFile(self.authData, newPath);
    if (error == nil) {
        self.savedPath = newPath;
    }

    if (error != nil) {
        showDialog(@"Error while saving file", error.localizedDescription);
    }
    return error == nil;
}

@end
