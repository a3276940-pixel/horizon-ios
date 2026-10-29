#import "Foundation/Foundation.h"

typedef void(^Callback)(id status, BOOL success);

@interface BaseAuthenticator : NSObject

@property(class) BaseAuthenticator *current;

@property NSMutableDictionary *authData;
/// The file the account was loaded from (nil for a new one): saved back there.
@property NSString *savedPath;

/// The account saved as accounts/<name>.json, else the one whose username or xuid is `name`
/// in any file there (other Pojav-family launchers name the files by xuid).
+ (id)loadSavedName:(NSString *)name;
+ (NSString *)savedPathForName:(NSString *)name;
+ (NSDictionary *)tokenDataOfProfile:(NSString *)profile;

- (id)initWithInput:(NSString *)string;
- (void)loginWithCallback:(Callback)callback;
- (void)refreshTokenWithCallback:(Callback)callback;
- (BOOL)saveChanges;

@end

@interface LocalAuthenticator : BaseAuthenticator
@end

@interface MicrosoftAuthenticator : BaseAuthenticator

+ (void)clearTokenDataOfProfile:(NSString *)profile;

@end
